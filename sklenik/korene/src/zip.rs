//! **H240 – balík ZIP vlastným kódom** (vlastník 12. 12. 09:09: „balíčky v zip, aby sa dali importovať tie
//! šetriče … aby si to kamarát vedel naimportovať“). Podľa **PKWARE APPNOTE.TXT** (verzia 6.3.x): miestna hlavička
//! súboru (§4.3.7), ústredný adresár (§4.3.12) a koniec ústredného adresára (§4.3.16); metóda 0 „uložené“ (bez
//! kompresie – JPEG je už komprimovaný), bit 11 príznakov = mená v UTF-8 (príloha D), čas a dátum vo formáte MS-DOS
//! (§4.4.6), kontrolný súčet **CRC-32** (§4.4.7 – polynóm 0x04C11DB7 v obrátenom poradí 0xEDB88320, začiatok
//! a koniec s doplnkom, ako ISO 3309 / ITU-T V.42).
//!
//! - **Zápis** ([`ZapisZip`]) prúdom do súboru – celý balík sa nedrží v pamäti; bez ZIP64 (najviac 65 535 súborov
//!   a 4 GiB – inak chyba, nič potichu).
//! - **Čítanie** ([`CitanieZip`]) z `Read + Seek`: koniec ústredného adresára (aj s komentárom), ústredný adresár,
//!   potom každý súbor zvlášť s overením miestnej hlavičky, dĺžky a CRC-32. Iná metóda ako „uložené“, šifrovanie
//!   alebo ZIP64 = chyba (balíky ORCHIDEA také nie sú).
//! - **Bezpečné mená** ([`bezpecna_cesta`]) – ochrana proti „zip slip“: žiadna absolútna cesta, `..`, `\`, písmeno
//!   jednotky ani riadiace znaky; o povolenom tvare (priečinok balíka / súbor) rozhoduje volajúci.

use std::io::{self, Read, Seek, SeekFrom, Write};

const MIESTNA: u32 = 0x0403_4b50;
const USTREDNA: u32 = 0x0201_4b50;
const KONIEC: u32 = 0x0605_4b50;
/// Verzia potrebná na rozbalenie: 1.0 (uložené).
const VERZIA: u16 = 10;
/// Bit 11: meno a komentár v UTF-8 (APPNOTE príloha D).
const UTF8: u16 = 1 << 11;
/// Najdlhšie meno súboru v balíku.
pub const NAJDLHSIE_MENO: usize = 255;
/// Najviac súborov v balíku (bez ZIP64).
pub const NAJVIAC_SUBOROV: usize = 0xFFFF;

/// Tabuľka CRC-32 (obrátený polynóm 0xEDB88320) – vypočíta sa pri preklade.
const TABULKA: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
};

/// Priebežný CRC-32 (APPNOTE §4.4.7).
#[derive(Debug, Clone, Copy)]
pub struct Crc32(u32);

impl Default for Crc32 {
    fn default() -> Self {
        Crc32(0xFFFF_FFFF)
    }
}

impl Crc32 {
    pub fn pridaj(&mut self, d: &[u8]) {
        let mut c = self.0;
        for &b in d {
            c = TABULKA[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
        }
        self.0 = c;
    }

    pub fn hodnota(&self) -> u32 {
        self.0 ^ 0xFFFF_FFFF
    }
}

/// CRC-32 celých údajov.
pub fn crc32(d: &[u8]) -> u32 {
    let mut c = Crc32::default();
    c.pridaj(d);
    c.hodnota()
}

/// Čas a dátum MS-DOS (APPNOTE §4.4.6) z času UNIX (UTC; pred rokom 1980 → 1. 1. 1980).
pub fn cas_dos(unix_s: i64) -> (u16, u16) {
    let (r, m, d) = crate::cas::datum_z_dni(unix_s.div_euclid(86_400));
    if r < 1980 {
        return (0, (1 << 5) | 1);
    }
    let s = unix_s.rem_euclid(86_400);
    let cas = ((s / 3600) << 11) | (((s / 60) % 60) << 5) | ((s % 60) / 2);
    let datum = ((i64::from(r.min(2107)) - 1980) << 9) | (i64::from(m) << 5) | i64::from(d);
    (cas as u16, datum as u16)
}

/// **Ochrana proti „zip slip“:** meno súboru v balíku ako zložky cesty – len relatívna cesta oddelená `/`, žiadna
/// zložka prázdna, `.` ani `..`, žiadne `\`, `:` (písmeno jednotky, prúdy NTFS), riadiace znaky ani priveľké meno.
/// `None` = meno sa odmieta (celý balík sa odmietne – volajúci).
pub fn bezpecna_cesta(meno: &str) -> Option<Vec<&str>> {
    if meno.is_empty()
        || meno.len() > NAJDLHSIE_MENO
        || meno.starts_with('/')
        || meno.contains(['\\', ':', '\0'])
        || meno.chars().any(char::is_control)
    {
        return None;
    }
    let z: Vec<&str> = meno.split('/').collect();
    z.iter().all(|c| !c.is_empty() && *c != "." && *c != ".." && c.trim() == *c).then_some(z)
}

fn chyba(t: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, t.to_string())
}

/// Zápis balíka ZIP prúdom (metóda „uložené“).
#[derive(Debug)]
pub struct ZapisZip<W: Write> {
    von: W,
    pozicia: u64,
    adresar: Vec<u8>,
    suborov: usize,
    mena: std::collections::HashSet<String>,
}

impl<W: Write> ZapisZip<W> {
    pub fn novy(von: W) -> ZapisZip<W> {
        ZapisZip { von, pozicia: 0, adresar: Vec::new(), suborov: 0, mena: Default::default() }
    }

    /// Pridá súbor `meno` (bezpečné meno – [`bezpecna_cesta`]; každé meno raz) s časom `unix_s`.
    pub fn pridaj(&mut self, meno: &str, data: &[u8], unix_s: i64) -> io::Result<()> {
        if bezpecna_cesta(meno).is_none() {
            return Err(chyba("zip: nebezpečné meno súboru"));
        }
        if !self.mena.insert(meno.to_string()) {
            return Err(chyba("zip: meno súboru dvakrát"));
        }
        let dlzka = u32::try_from(data.len()).map_err(|_| chyba("zip: súbor nad 4 GiB (ZIP64 nie)"))?;
        let posun = u32::try_from(self.pozicia).map_err(|_| chyba("zip: balík nad 4 GiB (ZIP64 nie)"))?;
        if self.suborov >= NAJVIAC_SUBOROV {
            return Err(chyba("zip: viac ako 65 535 súborov (ZIP64 nie)"));
        }
        let (cas, datum) = cas_dos(unix_s);
        let crc = crc32(data);
        let m = meno.as_bytes();
        // spoločná časť miestnej hlavičky a ústredného adresára (od verzie potrebnej po dĺžku mena)
        let mut spolocne = Vec::with_capacity(26);
        spolocne.extend(VERZIA.to_le_bytes());
        spolocne.extend(UTF8.to_le_bytes());
        spolocne.extend(0u16.to_le_bytes()); // metóda 0 – uložené
        spolocne.extend(cas.to_le_bytes());
        spolocne.extend(datum.to_le_bytes());
        spolocne.extend(crc.to_le_bytes());
        spolocne.extend(dlzka.to_le_bytes()); // komprimovaná = nekomprimovaná
        spolocne.extend(dlzka.to_le_bytes());
        spolocne.extend((m.len() as u16).to_le_bytes());
        let mut h = Vec::with_capacity(30 + m.len());
        h.extend(MIESTNA.to_le_bytes());
        h.extend(&spolocne);
        h.extend(0u16.to_le_bytes()); // dĺžka doplnku
        h.extend(m);
        self.von.write_all(&h)?;
        self.von.write_all(data)?;
        let a = &mut self.adresar;
        a.extend(USTREDNA.to_le_bytes());
        a.extend(VERZIA.to_le_bytes()); // verzia, ktorá zapísala (MS-DOS, 1.0)
        a.extend(&spolocne);
        a.extend(0u16.to_le_bytes()); // doplnok
        a.extend(0u16.to_le_bytes()); // komentár
        a.extend(0u16.to_le_bytes()); // disk
        a.extend(0u16.to_le_bytes()); // vnútorné vlastnosti
        a.extend(0u32.to_le_bytes()); // vonkajšie vlastnosti
        a.extend(posun.to_le_bytes());
        a.extend(m);
        self.pozicia += h.len() as u64 + data.len() as u64;
        self.suborov += 1;
        Ok(())
    }

    /// Zapíše ústredný adresár a jeho koniec; vráti zapisovač (súbor) a počet bajtov balíka.
    pub fn dokonci(mut self) -> io::Result<(W, u64)> {
        let posun = u32::try_from(self.pozicia).map_err(|_| chyba("zip: balík nad 4 GiB (ZIP64 nie)"))?;
        let n = self.suborov as u16;
        self.von.write_all(&self.adresar)?;
        let mut k = Vec::with_capacity(22);
        k.extend(KONIEC.to_le_bytes());
        k.extend(0u16.to_le_bytes()); // číslo disku
        k.extend(0u16.to_le_bytes()); // disk s adresárom
        k.extend(n.to_le_bytes());
        k.extend(n.to_le_bytes());
        k.extend((self.adresar.len() as u32).to_le_bytes());
        k.extend(posun.to_le_bytes());
        k.extend(0u16.to_le_bytes()); // komentár
        self.von.write_all(&k)?;
        self.von.flush()?;
        let spolu = self.pozicia + self.adresar.len() as u64 + k.len() as u64;
        Ok((self.von, spolu))
    }
}

/// Súbor v ústrednom adresári.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuborZip {
    pub meno: String,
    pub dlzka: u64,
    pub crc: u32,
    metoda: u16,
    priznaky: u16,
    komprimovana: u64,
    posun: u64,
}

/// Čítanie balíka ZIP (len metóda „uložené“).
#[derive(Debug)]
pub struct CitanieZip<R: Read + Seek> {
    zdroj: R,
    pub subory: Vec<SuborZip>,
}

fn u16_(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

impl<R: Read + Seek> CitanieZip<R> {
    /// Prečíta ústredný adresár. Neplatný balík, ZIP64 alebo viac diskov = chyba.
    pub fn otvor(mut zdroj: R) -> io::Result<CitanieZip<R>> {
        let dlzka = zdroj.seek(SeekFrom::End(0))?;
        if dlzka < 22 {
            return Err(chyba("zip: priveľmi krátky súbor"));
        }
        // koniec adresára je v posledných 22 + 65 535 bajtoch (komentár)
        let chvost = dlzka.min(22 + 0xFFFF);
        zdroj.seek(SeekFrom::Start(dlzka - chvost))?;
        let mut t = vec![0u8; chvost as usize];
        zdroj.read_exact(&mut t)?;
        let k = (0..=t.len() - 22)
            .rev()
            .find(|&i| u32_(&t, i) == KONIEC && i + 22 + usize::from(u16_(&t, i + 20)) == t.len())
            .ok_or_else(|| chyba("zip: chýba koniec ústredného adresára"))?;
        let (disk, disk_adr) = (u16_(&t, k + 4), u16_(&t, k + 6));
        let (n_disk, n) = (u16_(&t, k + 8), u16_(&t, k + 10));
        let (velkost, posun) = (u64::from(u32_(&t, k + 12)), u64::from(u32_(&t, k + 16)));
        if disk != 0 || disk_adr != 0 || n_disk != n {
            return Err(chyba("zip: balík na viacerých diskoch"));
        }
        if n == 0xFFFF || velkost == 0xFFFF_FFFF || posun == 0xFFFF_FFFF {
            return Err(chyba("zip: ZIP64 sa nepodporuje"));
        }
        if posun + velkost > dlzka || velkost > 64 << 20 {
            return Err(chyba("zip: ústredný adresár mimo súboru"));
        }
        zdroj.seek(SeekFrom::Start(posun))?;
        let mut a = vec![0u8; velkost as usize];
        zdroj.read_exact(&mut a)?;
        let mut subory = Vec::with_capacity(usize::from(n));
        let mut i = 0usize;
        for _ in 0..n {
            if i + 46 > a.len() || u32_(&a, i) != USTREDNA {
                return Err(chyba("zip: poškodený ústredný adresár"));
            }
            let (ml, dl, kl) =
                (usize::from(u16_(&a, i + 28)), usize::from(u16_(&a, i + 30)), usize::from(u16_(&a, i + 32)));
            let meno_b = a.get(i + 46..i + 46 + ml).ok_or_else(|| chyba("zip: poškodené meno"))?;
            // H241: meno mimo UTF-8 (bez bitu 11 – Windows zapisuje mená v kódovej stránke OEM) sa číta s náhradnými
            // znakmi; balíky šetriča také meno aj tak odmietnu (`je_meno_obrazka`), súkromný Album mená nepoužíva
            let meno = String::from_utf8_lossy(meno_b).into_owned();
            subory.push(SuborZip {
                meno,
                priznaky: u16_(&a, i + 8),
                metoda: u16_(&a, i + 10),
                crc: u32_(&a, i + 16),
                komprimovana: u64::from(u32_(&a, i + 20)),
                dlzka: u64::from(u32_(&a, i + 24)),
                posun: u64::from(u32_(&a, i + 42)),
            });
            i += 46 + ml + dl + kl;
        }
        Ok(CitanieZip { zdroj, subory })
    }

    /// Obsah súboru `i` (najviac `najviac` bajtov) s overením miestnej hlavičky a CRC-32.
    pub fn citaj(&mut self, i: usize, najviac: u64) -> io::Result<Vec<u8>> {
        let s = self.subory.get(i).ok_or_else(|| chyba("zip: súbor nie je"))?.clone();
        if s.metoda != 0 || s.komprimovana != s.dlzka {
            return Err(chyba("zip: súbor je komprimovaný (balíky ORCHIDEA sú „uložené“)"));
        }
        if s.priznaky & 1 != 0 {
            return Err(chyba("zip: šifrovaný súbor"));
        }
        if s.dlzka > najviac {
            return Err(chyba("zip: súbor je priveľký"));
        }
        self.zdroj.seek(SeekFrom::Start(s.posun))?;
        let mut h = [0u8; 30];
        self.zdroj.read_exact(&mut h)?;
        if u32_(&h, 0) != MIESTNA || u16_(&h, 8) != 0 {
            return Err(chyba("zip: poškodená miestna hlavička"));
        }
        let (ml, dl) = (i64::from(u16_(&h, 26)), i64::from(u16_(&h, 28)));
        self.zdroj.seek(SeekFrom::Current(ml + dl))?;
        let mut d = vec![0u8; s.dlzka as usize];
        self.zdroj.read_exact(&mut d)?;
        if crc32(&d) != s.crc {
            return Err(chyba("zip: kontrolný súčet CRC-32 nesedí"));
        }
        Ok(d)
    }
}

/// **H241 – súkromný balík do Albumu** (vlastník 12. 12. 09:33): zip z PC alebo telefónu býva komprimovaný –
/// metóda 8 „deflate“ (APPNOTE §4.4.5, RFC 1951). Rozbaľuje volajúci (`rozbal(údaje, dĺžka)` – KLÍČ vlastným
/// dekodérom `orchidea_formaty::deflate`; KORENE dekodér nemá); dĺžka a CRC-32 sa overia tu.
/// Rozbaľovač DEFLATE volajúceho: (komprimované údaje, očakávaná dĺžka) → údaje.
pub type Rozbal<'a> = &'a dyn Fn(&[u8], usize) -> Option<Vec<u8>>;

/// **H241:** najväčší možný pomer rozbalenia DEFLATE 1032 : 1 – zhoda dĺžky 258 kódovaná najmenej 2 bitmi
/// (RFC 1951 §3.2.5).
pub const POMER_DEFLATE: u64 = 1032;

impl<R: Read + Seek> CitanieZip<R> {
    /// Súbor `i` je adresár (meno končí `/`).
    pub fn je_priecinok(&self, i: usize) -> bool {
        self.subory.get(i).is_some_and(|s| s.meno.ends_with('/'))
    }

    /// Obsah súboru `i` – „uložené“ alebo „deflate“ (cez `rozbal`), najviac `najviac` bajtov, s overením dĺžky
    /// a CRC-32. Iná metóda, šifrovanie alebo priveľký súbor = chyba.
    pub fn citaj_rozbal(&mut self, i: usize, najviac: u64, rozbal: Rozbal<'_>) -> io::Result<Vec<u8>> {
        let s = self.subory.get(i).ok_or_else(|| chyba("zip: súbor nie je"))?.clone();
        if s.metoda == 0 {
            return self.citaj(i, najviac);
        }
        if s.metoda != 8 {
            return Err(chyba("zip: neznáma metóda kompresie"));
        }
        if s.priznaky & 1 != 0 {
            return Err(chyba("zip: šifrovaný súbor"));
        }
        if s.dlzka > najviac || s.komprimovana > najviac.saturating_add(1 << 16) {
            return Err(chyba("zip: súbor je priveľký"));
        }
        // ochrana proti „zip bombe“: DEFLATE (RFC 1951) rozbalí najviac ≈ 1032 : 1 (dĺžka 258 za 2 bity) – deklarovaná
        // dĺžka nad tým je klamstvo; skutočnú dĺžku stráži `rozbal` (limit = deklarovaná dĺžka) a kontrola nižšie
        if s.dlzka > s.komprimovana.saturating_mul(POMER_DEFLATE).saturating_add(1024) {
            return Err(chyba("zip: nemožný pomer rozbalenia"));
        }
        // H249: ani opačne – kodér DEFLATE pri nestlačiteľných údajoch volí uložené bloky (5 B na 64 KiB), teda
        // komprimovaná ≤ dĺžka × 9/8 + 1 KiB; inak by mnoho položiek s malou deklarovanou dĺžkou, ktoré ukazujú na tie
        // isté veľké údaje, čítalo z USB stovky GB (strop rozbalených bajtov zipu by nestrážil nič)
        if s.komprimovana > s.dlzka.saturating_add(s.dlzka / 8).saturating_add(1024) {
            return Err(chyba("zip: nemožný pomer rozbalenia"));
        }
        self.zdroj.seek(SeekFrom::Start(s.posun))?;
        let mut h = [0u8; 30];
        self.zdroj.read_exact(&mut h)?;
        if u32_(&h, 0) != MIESTNA || u16_(&h, 8) != 8 {
            return Err(chyba("zip: poškodená miestna hlavička"));
        }
        let (ml, dl) = (i64::from(u16_(&h, 26)), i64::from(u16_(&h, 28)));
        self.zdroj.seek(SeekFrom::Current(ml + dl))?;
        let mut k = vec![0u8; s.komprimovana as usize];
        self.zdroj.read_exact(&mut k)?;
        let d = rozbal(&k, s.dlzka as usize).ok_or_else(|| chyba("zip: poškodené komprimované údaje"))?;
        if d.len() as u64 != s.dlzka || crc32(&d) != s.crc {
            return Err(chyba("zip: kontrolný súčet CRC-32 nesedí"));
        }
        Ok(d)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::Cursor;

    /// **H240:** CRC-32 – kontrolná hodnota „123456789“ (0xCBF43926 – katalóg CRC, ISO 3309) a priebežný výpočet.
    #[test]
    fn h240_crc32_kontrolna_hodnota() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
        let mut c = Crc32::default();
        c.pridaj(b"1234");
        c.pridaj(b"56789");
        assert_eq!(c.hodnota(), 0xCBF4_3926);
    }

    /// **H240:** zápis a čítanie – mená v UTF-8, obsah a CRC, prázdny súbor, dátum MS-DOS; poškodený bajt = chyba
    /// CRC; komentár na konci balíka nevadí.
    #[test]
    fn h240_zip_zapis_a_citanie() {
        let a = (0..70_000u32).map(|i| (i * 7) as u8).collect::<Vec<_>>();
        let mut z = ZapisZip::novy(Vec::new());
        z.pridaj("slovensko/ZOZNAM.TXT", "Bojnický zámok | CC BY-SA 4.0\n".as_bytes(), 1_765_530_000)
            .unwrap();
        z.pridaj("slovensko/0123456789abcdef.jpg", &a, 1_765_530_000).unwrap();
        z.pridaj("prazdny/ZOZNAM.TXT", b"", 0).unwrap();
        assert!(z.pridaj("slovensko/ZOZNAM.TXT", b"x", 0).is_err(), "meno dvakrát");
        assert!(z.pridaj("../zly", b"x", 0).is_err(), "nebezpečné meno sa nezapíše");
        let (mut d, n) = z.dokonci().unwrap();
        assert_eq!(n as usize, d.len());
        let mut c = CitanieZip::otvor(Cursor::new(d.clone())).unwrap();
        let mena: Vec<&str> = c.subory.iter().map(|s| s.meno.as_str()).collect();
        assert_eq!(mena, ["slovensko/ZOZNAM.TXT", "slovensko/0123456789abcdef.jpg", "prazdny/ZOZNAM.TXT"]);
        assert_eq!(c.citaj(0, 1 << 20).unwrap(), "Bojnický zámok | CC BY-SA 4.0\n".as_bytes());
        assert_eq!(c.citaj(1, 1 << 20).unwrap(), a);
        assert!(c.citaj(1, 1000).is_err(), "limit veľkosti");
        assert_eq!(c.citaj(2, 10).unwrap(), b"");
        // dátum 12. 12. 2025 (1 765 530 000 s) – rok 45 od 1980, mesiac 12, deň 12
        assert_eq!(cas_dos(1_765_530_000).1, (45 << 9) | (12 << 5) | 12);
        // komentár na konci (iné programy ho pridávajú)
        let mut s_koment = d.clone();
        let k = s_koment.len() - 2;
        s_koment[k..].copy_from_slice(&5u16.to_le_bytes());
        s_koment.extend(b"ahoj!");
        assert_eq!(CitanieZip::otvor(Cursor::new(s_koment)).unwrap().subory.len(), 3);
        // poškodený obsah
        let i = d.len() / 2;
        d[i] ^= 0xFF;
        let mut c = CitanieZip::otvor(Cursor::new(d)).unwrap();
        assert!(c.citaj(1, 1 << 20).unwrap_err().to_string().contains("CRC-32"));
        assert!(CitanieZip::otvor(Cursor::new(b"PK\x03\x04 nie zip".to_vec())).is_err());
    }

    /// **H240 – zip slip:** cesty mimo priečinka, absolútne, so spätnou lomkou, písmenom jednotky, prázdnou
    /// zložkou alebo riadiacim znakom sa odmietnu.
    #[test]
    fn h240_bezpecne_mena() {
        assert_eq!(bezpecna_cesta("slovensko/ab.jpg"), Some(vec!["slovensko", "ab.jpg"]));
        for zle in [
            "../ab.jpg",
            "slovensko/../../etc/passwd",
            "/etc/passwd",
            "slovensko\\..\\ab.jpg",
            "C:/Windows/ab.jpg",
            "slovensko//ab.jpg",
            "slovensko/./ab.jpg",
            "slovensko/ab.jpg\n",
            "slovensko/ ab.jpg",
            "",
        ] {
            assert!(bezpecna_cesta(zle).is_none(), "{zle:?}");
        }
    }

    /// **H241 – metóda 8 a mená mimo UTF-8:** rozbalenie cez volajúceho (tu skúšobné „rozbalenie“ = obrátenie
    /// bajtov), overenie dĺžky a CRC-32; neznáma metóda a zlé rozbalenie = chyba; meno v kódovej stránke OEM sa
    /// prečíta s náhradným znakom (celý balík sa kvôli nemu neodmietne).
    #[test]
    fn h241_deflate_cez_volajuceho_a_meno_oem() {
        let a: Vec<u8> = (0..500u32).map(|i| (i * 13) as u8).collect();
        let mut z = ZapisZip::novy(Vec::new());
        z.pridaj("album/a.jpg", &a, 0).unwrap();
        let (mut d, _) = z.dokonci().unwrap();
        // „komprimované“ = obrátené bajty; metóda 8 v miestnej hlavičke aj v ústrednom adresári
        let mut c = CitanieZip::otvor(Cursor::new(d.clone())).unwrap();
        let (posun, ml) = (c.subory[0].posun as usize, "album/a.jpg".len());
        let ustredna = d.windows(4).position(|w| w == USTREDNA.to_le_bytes()).unwrap();
        d[posun + 30 + ml..posun + 30 + ml + a.len()].reverse();
        d[posun + 8] = 8;
        d[ustredna + 10] = 8;
        let obrat = |k: &[u8], n: usize| (k.len() == n).then(|| k.iter().rev().copied().collect::<Vec<u8>>());
        let mut c8 = CitanieZip::otvor(Cursor::new(d.clone())).unwrap();
        assert_eq!(c8.citaj_rozbal(0, 1 << 20, &obrat).unwrap(), a);
        assert!(c8.citaj(0, 1 << 20).is_err(), "citaj() komprimované nevie");
        assert!(c8.citaj_rozbal(0, 100, &obrat).is_err(), "limit");
        assert!(c8.citaj_rozbal(0, 1 << 20, &|_: &[u8], _| Some(vec![0u8; 500])).is_err(), "CRC-32");
        assert!(c8.citaj_rozbal(0, 1 << 20, &|_: &[u8], _| None).is_err());
        assert_eq!(c.citaj_rozbal(0, 1 << 20, &|_: &[u8], _| None).unwrap(), a, "uložené bez rozbaľovania");
        assert!(!c.je_priecinok(0));
        let mut d9 = d.clone();
        d9[ustredna + 10] = 9;
        assert!(CitanieZip::otvor(Cursor::new(d9)).unwrap().citaj_rozbal(0, 1 << 20, &obrat).is_err());
        // „zip bomba“: deklarovaná dĺžka nad 1032 × komprimovaná = chyba skôr, ako sa niečo rozbalí
        let mut bomba = d.clone();
        bomba[ustredna + 24..ustredna + 28].copy_from_slice(&600_000u32.to_le_bytes());
        let mut cb = CitanieZip::otvor(Cursor::new(bomba)).unwrap();
        let e = cb.citaj_rozbal(0, 1 << 30, &|_: &[u8], _| panic!("nesmie rozbaľovať")).unwrap_err();
        assert!(e.to_string().contains("pomer"), "{e}");
        // H249: opačne – komprimovaná dĺžka ďaleko nad deklarovanou (položky ukazujúce na cudzie veľké údaje)
        let mut citanie = d.clone();
        citanie[ustredna + 20..ustredna + 24].copy_from_slice(&100_000u32.to_le_bytes());
        let mut cc = CitanieZip::otvor(Cursor::new(citanie)).unwrap();
        let e = cc.citaj_rozbal(0, 1 << 30, &|_: &[u8], _| panic!("nesmie rozbaľovať")).unwrap_err();
        assert!(e.to_string().contains("pomer"), "{e}");
        // meno „album/\x9f.jpg“ (OEM) – náhradný znak, nie chyba
        let mut oem = d.clone();
        let i = ustredna + 46 + "album/".len();
        oem[i] = 0x9F;
        let c = CitanieZip::otvor(Cursor::new(oem)).unwrap();
        assert!(c.subory[0].meno.contains('\u{FFFD}'), "{}", c.subory[0].meno);
    }
}

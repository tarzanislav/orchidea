//! Obraz priamo zo stiahnutého súboru ZIP (napr. výstup CI z GitHubu) – vlastné rozbalenie.
//!
//! Prečíta centrálny adresár ZIP (aj ZIP64), nájde v ňom obraz `.img` a rozbalí ho do dočasného súboru
//! (metóda „uložené“ alebo „deflate“ podľa RFC 1951) s kontrolou CRC-32. Používateľ tak nemusí nič
//! rozbaľovať ručne.

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

fn chyba(text: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text.into())
}

// ---- CRC-32 (IEEE 802.3, obrátený polynóm 0xEDB88320) – od H423 zo spoločného balíka `orchidea-pomocky` ----

/// Priebežný výpočet CRC-32.
pub use orchidea_pomocky::crc32::Crc32;

// ---- rozbalenie DEFLATE (RFC 1951) ----

/// Kanonický Huffmanov kód: počty kódov danej dĺžky a symboly zoradené podľa kódu.
struct Kod {
    pocty: [u16; 16],
    symboly: Vec<u16>,
}

impl Kod {
    fn z_dlzok(dlzky: &[u8]) -> io::Result<Kod> {
        let mut pocty = [0u16; 16];
        for &d in dlzky {
            pocty[d as usize] += 1;
        }
        // kontrola, že kód nie je preplnený
        let mut zostava: i32 = 1;
        for &p in &pocty[1..] {
            zostava = (zostava << 1) - p as i32;
            if zostava < 0 {
                return Err(chyba("ZIP: neplatný Huffmanov kód"));
            }
        }
        let mut posuny = [0u16; 16];
        for d in 1..15 {
            posuny[d + 1] = posuny[d] + pocty[d];
        }
        let mut symboly = vec![0u16; dlzky.len()];
        for (s, &d) in dlzky.iter().enumerate() {
            if d != 0 {
                symboly[posuny[d as usize] as usize] = s as u16;
                posuny[d as usize] += 1;
            }
        }
        pocty[0] = 0;
        Ok(Kod { pocty, symboly })
    }
}

struct Citac<'a> {
    data: &'a [u8],
    poz: usize,
    zasoba: u64,
    bitov: u32,
}

impl Citac<'_> {
    fn bity(&mut self, n: u32) -> io::Result<u32> {
        while self.bitov < n {
            let b = *self.data.get(self.poz).ok_or_else(|| chyba("ZIP: údaje sú skrátené"))?;
            self.poz += 1;
            self.zasoba |= (b as u64) << self.bitov;
            self.bitov += 8;
        }
        let v = (self.zasoba & ((1u64 << n) - 1)) as u32;
        self.zasoba >>= n;
        self.bitov -= n;
        Ok(v)
    }

    fn symbol(&mut self, k: &Kod) -> io::Result<u16> {
        let (mut kod, mut prvy, mut index) = (0i32, 0i32, 0i32);
        for d in 1..16 {
            kod |= self.bity(1)? as i32;
            let pocet = k.pocty[d] as i32;
            if kod - pocet < prvy {
                return Ok(k.symboly[(index + kod - prvy) as usize]);
            }
            index += pocet;
            prvy = (prvy + pocet) << 1;
            kod <<= 1;
        }
        Err(chyba("ZIP: neplatný kód v údajoch"))
    }
}

const DLZKA_ZAKLAD: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195,
    227, 258,
];
const DLZKA_NAVYSE: [u8; 29] =
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const VZDIAL_ZAKLAD: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
    4097, 6145, 8193, 12289, 16385, 24577,
];
const VZDIAL_NAVYSE: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const PORADIE_DLZOK: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// Výstup s oknom 32 KB pre spätné odkazy; hotové údaje odchádzajú do `ciel`.
struct Vystup<'a, W: Write> {
    buf: Vec<u8>,
    ciel: &'a mut W,
    crc: Crc32,
    celkom: u64,
}

impl<W: Write> Vystup<'_, W> {
    const OKNO: usize = 32 * 1024;

    fn odosli(&mut self, vsetko: bool) -> io::Result<()> {
        let ponechaj = if vsetko { 0 } else { Self::OKNO };
        if self.buf.len() > ponechaj {
            let n = self.buf.len() - ponechaj;
            self.ciel.write_all(&self.buf[..n])?;
            self.crc.pridaj(&self.buf[..n]);
            self.celkom += n as u64;
            self.buf.drain(..n);
        }
        Ok(())
    }

    fn bajt(&mut self, b: u8) -> io::Result<()> {
        self.buf.push(b);
        if self.buf.len() >= 1 << 20 {
            self.odosli(false)?;
        }
        Ok(())
    }

    fn kopia(&mut self, vzdialenost: usize, dlzka: usize) -> io::Result<()> {
        if vzdialenost > self.buf.len() {
            return Err(chyba("ZIP: odkaz pred začiatok údajov"));
        }
        let start = self.buf.len() - vzdialenost;
        for i in 0..dlzka {
            let b = self.buf[start + i];
            self.buf.push(b);
        }
        if self.buf.len() >= 1 << 20 {
            self.odosli(false)?;
        }
        Ok(())
    }
}

fn blok_kodmi<W: Write>(c: &mut Citac, v: &mut Vystup<W>, lit: &Kod, vzd: &Kod) -> io::Result<()> {
    loop {
        let s = c.symbol(lit)? as usize;
        match s {
            0..=255 => v.bajt(s as u8)?,
            256 => return Ok(()),
            257..=285 => {
                let i = s - 257;
                let dlzka = DLZKA_ZAKLAD[i] as usize + c.bity(DLZKA_NAVYSE[i] as u32)? as usize;
                let j = c.symbol(vzd)? as usize;
                if j >= 30 {
                    return Err(chyba("ZIP: neplatná vzdialenosť"));
                }
                let vzdialenost = VZDIAL_ZAKLAD[j] as usize + c.bity(VZDIAL_NAVYSE[j] as u32)? as usize;
                v.kopia(vzdialenost, dlzka)?;
            }
            _ => return Err(chyba("ZIP: neplatný symbol")),
        }
    }
}

/// Rozbalí prúd DEFLATE do `ciel`. Vráti (počet bajtov, CRC-32 výstupu).
pub fn rozbal_deflate<W: Write>(data: &[u8], ciel: &mut W) -> io::Result<(u64, u32)> {
    let mut c = Citac { data, poz: 0, zasoba: 0, bitov: 0 };
    let mut v = Vystup { buf: Vec::with_capacity(2 << 20), ciel, crc: Crc32::novy(), celkom: 0 };
    let mut pevne_dlzky = [0u8; 288];
    for (i, d) in pevne_dlzky.iter_mut().enumerate() {
        *d = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let pevny_lit = Kod::z_dlzok(&pevne_dlzky)?;
    let pevna_vzd = Kod::z_dlzok(&[5u8; 30])?;
    loop {
        let posledny = c.bity(1)? == 1;
        match c.bity(2)? {
            0 => {
                // uložený blok: zarovnanie na bajt, dĺžka a jej doplnok
                c.zasoba = 0;
                c.bitov = 0;
                let hlava = data.get(c.poz..c.poz + 4).ok_or_else(|| chyba("ZIP: skrátený blok"))?;
                let dlzka = u16::from_le_bytes([hlava[0], hlava[1]]);
                if dlzka != !u16::from_le_bytes([hlava[2], hlava[3]]) {
                    return Err(chyba("ZIP: poškodený uložený blok"));
                }
                c.poz += 4;
                let kus =
                    data.get(c.poz..c.poz + dlzka as usize).ok_or_else(|| chyba("ZIP: skrátený blok"))?;
                for &b in kus {
                    v.bajt(b)?;
                }
                c.poz += dlzka as usize;
            }
            1 => blok_kodmi(&mut c, &mut v, &pevny_lit, &pevna_vzd)?,
            2 => {
                let hlit = c.bity(5)? as usize + 257;
                let hdist = c.bity(5)? as usize + 1;
                let hclen = c.bity(4)? as usize + 4;
                let mut dl = [0u8; 19];
                for &i in &PORADIE_DLZOK[..hclen] {
                    dl[i] = c.bity(3)? as u8;
                }
                let kod_dlzok = Kod::z_dlzok(&dl)?;
                let mut dlzky = vec![0u8; hlit + hdist];
                let mut i = 0;
                while i < hlit + hdist {
                    let s = c.symbol(&kod_dlzok)?;
                    let (hodnota, opakuj) = match s {
                        0..=15 => (s as u8, 1),
                        16 => {
                            let pred = *dlzky
                                .get(i.wrapping_sub(1))
                                .ok_or_else(|| chyba("ZIP: opakovanie bez dĺžky"))?;
                            (pred, 3 + c.bity(2)? as usize)
                        }
                        17 => (0, 3 + c.bity(3)? as usize),
                        _ => (0, 11 + c.bity(7)? as usize),
                    };
                    if i + opakuj > dlzky.len() {
                        return Err(chyba("ZIP: priveľa dĺžok kódu"));
                    }
                    dlzky[i..i + opakuj].fill(hodnota);
                    i += opakuj;
                }
                if dlzky[256] == 0 {
                    return Err(chyba("ZIP: chýba koniec bloku"));
                }
                let lit = Kod::z_dlzok(&dlzky[..hlit])?;
                let vzd = Kod::z_dlzok(&dlzky[hlit..])?;
                blok_kodmi(&mut c, &mut v, &lit, &vzd)?;
            }
            _ => return Err(chyba("ZIP: neplatný druh bloku")),
        }
        if posledny {
            break;
        }
    }
    v.odosli(true)?;
    Ok((v.celkom, v.crc.hodnota()))
}

// ---- súbor ZIP ----

/// Položka centrálneho adresára.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Polozka {
    pub meno: String,
    pub metoda: u16,
    pub crc: u32,
    pub zbalene: u64,
    pub velkost: u64,
    pub posun_hlavicky: u64,
}

fn u16_(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn u64_(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().expect("8 bajtov"))
}

/// Prečíta zoznam položiek ZIP (aj ZIP64).
pub fn polozky<R: Read + Seek>(f: &mut R) -> io::Result<Vec<Polozka>> {
    let dlzka = f.seek(SeekFrom::End(0))?;
    let chvost = dlzka.min(65_557 + 20);
    f.seek(SeekFrom::Start(dlzka - chvost))?;
    let mut t = vec![0u8; chvost as usize];
    f.read_exact(&mut t)?;
    let koniec = (0..t.len().saturating_sub(21))
        .rev()
        .find(|&i| u32_(&t, i) == 0x0605_4b50)
        .ok_or_else(|| chyba("nie je to súbor ZIP"))?;
    let mut pocet = u16_(&t, koniec + 10) as u64;
    let mut velkost_adr = u32_(&t, koniec + 12) as u64;
    let mut posun_adr = u32_(&t, koniec + 16) as u64;
    // ZIP64: lokátor 20 bajtov pred koncom adresára
    if (posun_adr == 0xFFFF_FFFF || pocet == 0xFFFF) && koniec >= 20 && u32_(&t, koniec - 20) == 0x0706_4b50 {
        let poz = u64_(&t, koniec - 20 + 8);
        f.seek(SeekFrom::Start(poz))?;
        let mut z = [0u8; 56];
        f.read_exact(&mut z)?;
        if u32_(&z, 0) != 0x0606_4b50 {
            return Err(chyba("ZIP64: poškodený koniec adresára"));
        }
        pocet = u64_(&z, 32);
        velkost_adr = u64_(&z, 40);
        posun_adr = u64_(&z, 48);
    }
    if velkost_adr > 64 << 20 {
        return Err(chyba("ZIP: príliš veľký adresár"));
    }
    f.seek(SeekFrom::Start(posun_adr))?;
    let mut a = vec![0u8; velkost_adr as usize];
    f.read_exact(&mut a)?;
    let mut out = Vec::new();
    let mut i = 0;
    for _ in 0..pocet {
        if i + 46 > a.len() || u32_(&a, i) != 0x0201_4b50 {
            return Err(chyba("ZIP: poškodený adresár"));
        }
        let (n, e, k) = (u16_(&a, i + 28) as usize, u16_(&a, i + 30) as usize, u16_(&a, i + 32) as usize);
        let meno =
            String::from_utf8_lossy(a.get(i + 46..i + 46 + n).ok_or_else(|| chyba("ZIP: skrátený adresár"))?)
                .into_owned();
        let mut p = Polozka {
            meno,
            metoda: u16_(&a, i + 10),
            crc: u32_(&a, i + 16),
            zbalene: u32_(&a, i + 20) as u64,
            velkost: u32_(&a, i + 24) as u64,
            posun_hlavicky: u32_(&a, i + 42) as u64,
        };
        // rozšírenie ZIP64 (0x0001): len polia, ktoré majú v hlavičke 0xFFFFFFFF, v tomto poradí
        let extra = a.get(i + 46 + n..i + 46 + n + e).unwrap_or(&[]);
        let mut j = 0;
        while j + 4 <= extra.len() {
            let (id, dl) = (u16_(extra, j), u16_(extra, j + 2) as usize);
            if id == 1 {
                let mut q = j + 4;
                for pole in [&mut p.velkost, &mut p.zbalene, &mut p.posun_hlavicky] {
                    if *pole == 0xFFFF_FFFF && q + 8 <= extra.len() {
                        *pole = u64_(extra, q);
                        q += 8;
                    }
                }
            }
            j += 4 + dl;
        }
        out.push(p);
        i += 46 + n + e + k;
    }
    Ok(out)
}

/// Vyberie obraz: prvý súbor `.img` (prednosť má názov s „orchidea“ alebo starším „sklenik“).
pub fn vyber_obraz(p: &[Polozka]) -> Option<&Polozka> {
    let img = |x: &&Polozka| x.meno.to_ascii_lowercase().ends_with(".img");
    p.iter()
        .filter(img)
        .find(|x| {
            let m = x.meno.to_ascii_lowercase();
            m.contains("orchidea") || m.contains("sklenik")
        })
        .or_else(|| p.iter().find(img))
}

/// **A H442 (vlastník 25. 12. 2026: „dávaj už reálne názvy“):** je to meno stiahnutého obrazu ORCHIDEA OS z GitHubu?
/// Od 25. 12. 2026 `orchidea-obraz.zip`, `orchidea-obraz.img`, `orchidea-obraz-hybrid.zip`; staršie `sklenik-rpi*`.
/// `meno` malými písmenami. Iné súbory `orchidea-…` (napr. `orchidea-zapisovac-windows.zip`) obraz nie sú.
pub fn je_meno_stiahnuteho_obrazu(meno: &str) -> bool {
    (meno.starts_with("orchidea-obraz") || meno.starts_with("sklenik"))
        && (meno.ends_with(".img") || meno.ends_with(".zip"))
}

/// Rozbalí položku do `ciel` a overí CRC-32.
pub fn rozbal<R: Read + Seek, W: Write>(f: &mut R, p: &Polozka, ciel: &mut W) -> io::Result<u64> {
    f.seek(SeekFrom::Start(p.posun_hlavicky))?;
    let mut h = [0u8; 30];
    f.read_exact(&mut h)?;
    if u32_(&h, 0) != 0x0403_4b50 {
        return Err(chyba("ZIP: poškodená hlavička položky"));
    }
    let preskoc = u16_(&h, 26) as i64 + u16_(&h, 28) as i64;
    f.seek(SeekFrom::Current(preskoc))?;
    if p.zbalene > 8 << 30 {
        return Err(chyba("ZIP: položka je príliš veľká"));
    }
    let mut zbalene = vec![0u8; p.zbalene as usize];
    f.read_exact(&mut zbalene)?;
    let (n, crc) = match p.metoda {
        0 => {
            ciel.write_all(&zbalene)?;
            let mut c = Crc32::novy();
            c.pridaj(&zbalene);
            (zbalene.len() as u64, c.hodnota())
        }
        8 => rozbal_deflate(&zbalene, ciel)?,
        m => return Err(chyba(format!("ZIP: nepodporovaná metóda {m}"))),
    };
    if n != p.velkost || crc != p.crc {
        return Err(chyba("ZIP: rozbalený obraz nesedí (veľkosť alebo CRC) – súbor je poškodený"));
    }
    Ok(n)
}

/// Ak je `cesta` súbor ZIP, rozbalí z neho obraz do dočasného priečinka a vráti cestu k nemu
/// (a `true` = dočasný súbor, po zápise ho treba zmazať). Inak vráti pôvodnú cestu.
pub fn priprav_obraz(cesta: &Path) -> io::Result<(PathBuf, bool)> {
    let mut f = File::open(cesta)?;
    let mut znacka = [0u8; 4];
    let je_zip = f.read(&mut znacka)? == 4 && znacka == *b"PK\x03\x04";
    if !je_zip {
        return Ok((cesta.to_path_buf(), false));
    }
    let zoznam = polozky(&mut f)?;
    let p = vyber_obraz(&zoznam).ok_or_else(|| chyba("v súbore ZIP nie je obraz .img"))?;
    let meno =
        Path::new(&p.meno).file_name().map_or("obraz.img".into(), |m| m.to_string_lossy().into_owned());
    let docasny = std::env::temp_dir().join(format!("sadic-{}-{meno}", std::process::id()));
    let mut w = BufWriter::new(File::create(&docasny)?);
    let vysledok = rozbal(&mut f, p, &mut w).and_then(|_| w.flush());
    drop(w);
    if let Err(e) = vysledok {
        let _ = std::fs::remove_file(&docasny);
        return Err(e);
    }
    Ok((docasny, true))
}

/// Zapisovač s hlásením priebehu (hotové, spolu).
struct SPriebehom<'a, W: Write + ?Sized> {
    w: &'a mut W,
    hotovo: u64,
    spolu: u64,
    priebeh: &'a mut dyn FnMut(u64, u64),
}

impl<W: Write + ?Sized> Write for SPriebehom<'_, W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.w.write(b)?;
        self.hotovo += n as u64;
        (self.priebeh)(self.hotovo, self.spolu);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}

/// H165: malý súbor z pamäte na čerstvý druhý oddiel – (cesta s `/`, obsah); napr. pamäť balíka `_domov`
/// `ORCHIDEA/NASTAVENIA/DOMOV/zberac-1` ([`crate::domov_karta`]).
pub type SuborZPamate = (String, Vec<u8>);

/// Súbor pre čerstvý druhý oddiel karty: položka `HYBRID/` zo ZIP-u karty (R278) alebo **H182** súbor zo zoznamu
/// obrazu s druhým oddielom ([`crate::obraz_s2`] – obrazy „so S2“ a „bez S2“).
#[derive(Debug, Clone)]
enum ZdrojDruheho {
    Zip(Polozka),
    Obraz(crate::obraz_s2::PolozkaObrazu),
}

impl ZdrojDruheho {
    fn cesta(&self) -> &str {
        match self {
            ZdrojDruheho::Zip(p) => &p.meno,
            ZdrojDruheho::Obraz(p) => &p.cesta,
        }
    }
    fn dlzka(&self) -> u64 {
        match self {
            ZdrojDruheho::Zip(p) => p.velkost,
            ZdrojDruheho::Obraz(p) => p.dlzka,
        }
    }
    fn crc(&self) -> u32 {
        match self {
            ZdrojDruheho::Zip(p) => p.crc,
            ZdrojDruheho::Obraz(p) => p.crc,
        }
    }
    /// Meno do správy – bez mien súkromných doplnkov (`HYBRID/doplnky/…` → „balík S2“).
    fn do_spravy(&self) -> &str {
        if self.cesta().starts_with(DOPLNKY_NA_DRUHOM) { BALIK_S2 } else { self.cesta() }
    }
}

/// Priečinok súkromných doplnkov na druhom oddiele.
const DOPLNKY_NA_DRUHOM: &str = "HYBRID/doplnky/";
/// H182 (nález H188 D2): namiesto mena súkromného balíka v každej správe (okno, výstup, `zapisane.txt`).
pub const BALIK_S2: &str = "balík S2";

/// Text bez mien súkromných balíkov: každá cesta `HYBRID/doplnky/…` aj samotné meno súboru → [`BALIK_S2`].
pub fn bez_mien_balikov<'a>(t: &str, cesty: impl IntoIterator<Item = &'a str>) -> String {
    let mut t = t.to_string();
    for c in cesty {
        if let Some(meno) = c.strip_prefix(DOPLNKY_NA_DRUHOM) {
            t = t.replace(c, BALIK_S2);
            if !meno.is_empty() {
                t = t.replace(meno, BALIK_S2);
            }
        }
    }
    t
}

/// Súbory pre druhý oddiel zo zdroja zápisu: `HYBRID/` zo ZIP-u karty, H182 zoznam obrazu s druhým oddielom
/// (`true` = z obrazu); inak nič (obyčajný obraz).
fn subory_zdroja(obraz: &Path) -> Result<(Vec<ZdrojDruheho>, bool), String> {
    let mut f = File::open(obraz).map_err(|e| e.to_string())?;
    let mut znacka = [0u8; 4];
    if f.read(&mut znacka).map_err(|e| e.to_string())? == 4 && znacka == *b"PK\x03\x04" {
        let v = polozky(&mut f)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|p| p.meno.starts_with("HYBRID/") && !p.meno.ends_with('/'))
            .map(ZdrojDruheho::Zip)
            .collect();
        return Ok((v, false));
    }
    match crate::obraz_s2::rozpoznaj(&mut f) {
        None => Ok((Vec::new(), false)),
        Some(Ok(o)) => Ok((o.subory.into_iter().map(ZdrojDruheho::Obraz).collect(), true)),
        Some(Err(e)) => Err(e),
    }
}

/// H263: súbory zdroja pre 2. oddiel – cesta a dĺžka (zachovanie údajov: kontrola miesta na novej karte, súbory,
/// ktoré zdroj prinesie nové, sa zo starej karty nezálohujú).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn subory_zdroja_druheho(obraz: &Path) -> Vec<(String, u64)> {
    subory_zdroja(obraz)
        .map(|(v, _)| v.iter().map(|p| (p.cesta().to_string(), p.dlzka())).collect())
        .unwrap_or_default()
}

/// R278: súbory `HYBRID/` zo ZIP-u (`vybrane`) a H165 súbory z pamäte (`dalsie`) na naformátovaný druhý oddiel `z`
/// jedným zápisom (KORENE – dlhé mená, súvislo, obe FAT); potom **každý súbor prečíta z disku späť**: `HYBRID/`
/// porovná CRC-32 so ZIP-om, súbory z pamäte bajt po bajte. Priebeh (hotové, spolu) zahŕňa zápis aj kontrolu
/// čítaním súborov `HYBRID/`.
#[allow(clippy::too_many_arguments)]
fn zapis_na_druhy<D: Read + Write + Seek>(
    disk: &mut D,
    z: &sklenik_korene::oddiel::Zaznam,
    obraz: &Path,
    vybrane: &[ZdrojDruheho],
    vratit: &[crate::zachovaj::NaVratenie],
    dalsie: &[SuborZPamate],
    unix_s: i64,
    priebeh: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    use sklenik_korene::oddiel::{SuborNaOddiel, zapis_subory};
    let mut f = if vybrane.is_empty() { None } else { Some(File::open(obraz).map_err(|e| e.to_string())?) };
    let mut subory: Vec<SuborNaOddiel> = vybrane
        .iter()
        .map(|p| SuborNaOddiel { cesta: p.cesta().to_string(), dlzka: p.dlzka(), cas: None })
        .collect();
    // H263: údaje starej karty zo zálohy na PC (s pôvodným časom zmeny)
    subory.extend(vratit.iter().map(|v| SuborNaOddiel {
        cesta: v.s.cesta.clone(),
        dlzka: v.s.dlzka,
        cas: Some(v.s.cas),
    }));
    subory.extend(dalsie.iter().map(|(c, d)| SuborNaOddiel {
        cesta: c.clone(),
        dlzka: d.len() as u64,
        cas: None,
    }));
    let (nv, nr) = (vybrane.len(), vratit.len());
    let spolu: u64 =
        vybrane.iter().map(ZdrojDruheho::dlzka).sum::<u64>() + vratit.iter().map(|v| v.s.dlzka).sum::<u64>();
    let mut hotovo = 0u64;
    let posuny = zapis_subory(disk, z, unix_s, &subory, &mut |i, w| match (vybrane.get(i), f.as_mut()) {
        // H263: súbor zo zálohy na PC
        _ if (nv..nv + nr).contains(&i) => {
            let v = &vratit[i - nv];
            let mut s = SPriebehom { w, hotovo, spolu: 2 * spolu, priebeh: &mut *priebeh };
            let r = File::open(&v.na_pc).and_then(|p| {
                let n = io::copy(&mut p.take(v.s.dlzka), &mut s)?;
                if n == v.s.dlzka {
                    Ok(())
                } else {
                    Err(io::Error::other("súbor je kratší než v zozname"))
                }
            });
            hotovo = s.hotovo;
            r.map_err(|e| io::Error::other(format!("záloha na PC {}: {e}", v.na_pc.display())))
        }
        (Some(p), Some(f)) => {
            let mut s = SPriebehom { w, hotovo, spolu: 2 * spolu, priebeh: &mut *priebeh };
            let r = match p {
                ZdrojDruheho::Zip(p) => rozbal(f, p, &mut s).map(|_| ()),
                // H182: súbor zo súboru obrazu (súvislé údaje od posunu zo zoznamu)
                ZdrojDruheho::Obraz(p) => f.seek(SeekFrom::Start(p.posun)).and_then(|_| {
                    let mut kus = vec![0u8; 4 << 20];
                    let mut zostava = p.dlzka;
                    while zostava > 0 {
                        let n = zostava.min(kus.len() as u64) as usize;
                        f.read_exact(&mut kus[..n])?;
                        s.write_all(&kus[..n])?;
                        zostava -= n as u64;
                    }
                    Ok(())
                }),
            };
            hotovo = s.hotovo;
            r
        }
        _ => w.write_all(&dalsie[i - nv - nr].1),
    })
    .map_err(|e| bez_mien_balikov(&e, vybrane.iter().map(ZdrojDruheho::cesta)))?;
    // kontrola čítaním: obsah každého súboru z disku musí mať CRC-32 ako v ZIP-e (H182: ako v zozname obrazu a navyše
    // bajt po bajte so súborom obrazu)
    let mut kus = vec![0u8; 4 << 20];
    let mut zdroj = Vec::new();
    for (i, p) in vybrane.iter().enumerate() {
        let mut crc = Crc32::novy();
        let mut zostava = p.dlzka();
        let mut v_obraze = match p {
            ZdrojDruheho::Obraz(o) => Some(o.posun),
            ZdrojDruheho::Zip(_) => None,
        };
        disk.seek(SeekFrom::Start(posuny[i])).map_err(|e| e.to_string())?;
        while zostava > 0 {
            let n = zostava.min(kus.len() as u64) as usize;
            disk.read_exact(&mut kus[..n])
                .map_err(|e| format!("{}: kontrola čítaním: {e}", p.do_spravy()))?;
            if let (Some(od), Some(f)) = (v_obraze.as_mut(), f.as_mut()) {
                zdroj.resize(n, 0);
                f.seek(SeekFrom::Start(*od))
                    .and_then(|_| f.read_exact(&mut zdroj))
                    .map_err(|e| format!("{}: čítanie obrazu: {e}", p.do_spravy()))?;
                if zdroj[..] != kus[..n] {
                    return Err(format!(
                        "{}: na disku je iný obsah než v obraze – karta môže byť poškodená",
                        p.do_spravy()
                    ));
                }
                *od += n as u64;
            }
            crc.pridaj(&kus[..n]);
            zostava -= n as u64;
            hotovo += n as u64;
            priebeh(hotovo, 2 * spolu);
        }
        if crc.hodnota() != p.crc() {
            return Err(format!(
                "{}: na disku je iný obsah (CRC-32) – karta môže byť poškodená",
                p.do_spravy()
            ));
        }
    }
    // H263: súbory zo zálohy – odtlačok BLAKE3 z karty musí byť ten istý ako pri zálohe zo starej karty
    for (j, v) in vratit.iter().enumerate() {
        let mut h = orchidea_jadro::Hasovac::novy();
        let mut zostava = v.s.dlzka;
        disk.seek(SeekFrom::Start(posuny[nv + j])).map_err(|e| e.to_string())?;
        while zostava > 0 {
            let n = zostava.min(kus.len() as u64) as usize;
            disk.read_exact(&mut kus[..n])
                .map_err(|e| format!("údaje starej karty: kontrola čítaním: {e}"))?;
            h.pridaj(&kus[..n]);
            zostava -= n as u64;
            hotovo += n as u64;
            priebeh(hotovo, 2 * spolu);
        }
        if h.dokonci().to_string() != v.s.odtlacok {
            return Err(
                "údaje starej karty: na novej karte je iný obsah (odtlačok) – karta môže byť poškodená"
                    .into(),
            );
        }
    }
    // H165: súbory z pamäte bajt po bajte
    for (j, (cesta, d)) in dalsie.iter().enumerate().filter(|(_, (_, d))| !d.is_empty()) {
        let mut b = vec![0u8; d.len()];
        disk.seek(SeekFrom::Start(posuny[nv + nr + j]))
            .and_then(|_| disk.read_exact(&mut b))
            .map_err(|e| format!("{cesta}: kontrola čítaním: {e}"))?;
        if b != *d {
            return Err(format!("{cesta}: na disku je iný obsah – karta môže byť poškodená"));
        }
    }
    Ok(())
}

/// R278: ak je `obraz` ZIP so súbormi pod `HYBRID/` (karta s hybridným obrazom, karta-hybrid.yml), skopíruje ich
/// na naformátovaný druhý oddiel `z` a **každý súbor prečíta z disku späť a porovná CRC-32 so ZIP-om**; H165 tým
/// istým zápisom aj súbory z pamäte `dalsie` (pamäť `_domov`). `hybrid`: počet súborov a bajtov `HYBRID/` (`None`,
/// keď ZIP nie je alebo v ňom nie je `HYBRID/`); `dalsie`: počet súborov z pamäte (`None`, keď žiadne neboli).
pub fn kopiruj_na_druhy<D: Read + Write + Seek>(
    disk: &mut D,
    z: &sklenik_korene::oddiel::Zaznam,
    obraz: &Path,
    dalsie: &[SuborZPamate],
    zaloha: Option<&crate::zachovaj::Zaloha>,
    unix_s: i64,
    priebeh: &mut dyn FnMut(u64, u64),
) -> NaDruhom {
    // ZIP sa nedá prečítať → hybrid chyba, súbory z pamäte sa zapíšu aj tak
    let (mut vybrane, z_obrazu, chyba_zip) = match subory_zdroja(obraz) {
        Ok((v, o)) => (v, o, None),
        Err(e) => (Vec::new(), false, Some(bez_mien_balikov(&e, []))),
    };
    // H182: pamäť `_domov` z PC (novšia) nahradí tú istú pamäť zo súboru obrazu – celý jej priečinok
    let priecinok = |c: &str| c.rsplit_once('/').map_or(String::new(), |(p, _)| p.to_ascii_lowercase());
    let z_pc: Vec<String> = dalsie.iter().map(|(c, _)| priecinok(c)).collect();
    vybrane.retain(|p| !z_pc.contains(&priecinok(p.cesta())));
    // H263: údaje starej karty – súbor nového zdroja (hybrid zo ZIP-u, pamäť `_domov`) má prednosť
    let mut nove: Vec<&str> =
        vybrane.iter().map(ZdrojDruheho::cesta).chain(dalsie.iter().map(|(c, _)| c.as_str())).collect();
    // H364: slot nastavení Domova zo zálohy bez odpovede z TV na hlásenia chýb (z pamäte, kontrola bajt po bajte)
    let upravene = zaloha.map(|z| crate::zachovaj::bez_odpovede_tv(z, &nove)).unwrap_or_default();
    nove.extend(upravene.iter().map(|(c, _)| c.as_str()));
    let vratit = zaloha.map(|z| crate::zachovaj::na_vratenie(z, &nove)).unwrap_or_default();
    let vsetky_dalsie: Vec<SuborZPamate> = dalsie.iter().cloned().chain(upravene.iter().cloned()).collect();
    if vybrane.is_empty() && vsetky_dalsie.is_empty() && vratit.is_empty() {
        let zachovane = zaloha.map(|_| Ok(0)); // záloha bez súborov na 2. oddiel: 0, nie None (SKLENIK.TXT)
        return NaDruhom { hybrid: chyba_zip.map(Err), dalsie: None, z_obrazu, zachovane };
    }
    let r = zapis_na_druhy(disk, z, obraz, &vybrane, &vratit, &vsetky_dalsie, unix_s, priebeh)
        .map_err(|e| bez_mien_balikov(&e, vybrane.iter().map(ZdrojDruheho::cesta)));
    let spolu: u64 = vybrane.iter().map(ZdrojDruheho::dlzka).sum();
    NaDruhom {
        hybrid: match chyba_zip {
            Some(e) => Some(Err(e)),
            None => (!vybrane.is_empty()).then(|| r.clone().map(|()| (vybrane.len(), spolu))),
        },
        dalsie: (!dalsie.is_empty()).then(|| r.clone().map(|()| dalsie.len())),
        z_obrazu,
        zachovane: zaloha.map(|_| r.map(|()| vratit.len() + upravene.len())),
    }
}

/// Čo sa zapísalo na čerstvý druhý oddiel (pred zápisom záznamu do tabuľky oddielov).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct NaDruhom {
    /// `HYBRID/` zo ZIP-u (H182: súbory zo zoznamu obrazu): počet súborov a bajtov (`None` = nebolo čo)
    pub hybrid: Option<Result<(usize, u64), String>>,
    /// H165: súbory z pamäte (`None` = žiadne)
    pub dalsie: Option<Result<usize, String>>,
    /// H182: súbory sú zo zoznamu obrazu s druhým oddielom (nie zo ZIP-u)
    pub z_obrazu: bool,
    /// H263: údaje starej karty zo zálohy na PC – počet vrátených súborov (`None` = bez zálohy)
    pub zachovane: Option<Result<usize, String>>,
}

/// Výsledok druhého oddielu karty ORCHIDEA OS: oddiel (alebo chyba), kopírovanie `HYBRID/` (`None` = nebolo čo) a H165
/// súbory z pamäte (`None` = žiadne). H182: `z_obrazu` – súbory boli zo zoznamu obrazu s druhým oddielom;
/// `zo_zdroja` – koľko súborov zdroj (ZIP s `HYBRID/`, obraz so zoznamom) na 2. oddiel mal; `s2` – medzi nimi je
/// obraz hybridu aj balík S2 (dlaždica S2 na Domove).
#[derive(Debug)]
pub struct DruhyOddiel {
    pub oddiel: Result<sklenik_korene::oddiel::Zaznam, String>,
    pub hybrid: Option<Result<(usize, u64), String>>,
    pub dalsie: Option<Result<usize, String>>,
    pub z_obrazu: bool,
    pub zo_zdroja: usize,
    pub s2: bool,
    /// H263: údaje starej karty vrátené zo zálohy na PC (počet súborov); `None` = bez zálohy
    pub zachovane: Option<Result<usize, String>>,
}

impl DruhyOddiel {
    /// **H182 (H188 D3):** chyba, pre ktorú karta nie je hotová – zdroj mal súbory na 2. oddiel a oddiel sa nevytvoril
    /// alebo sa súbory nezapísali (záznam oddielu sa vtedy do tabuľky nezapíše). `None` = v poriadku.
    /// H263: aj keď sa údaje starej karty (záloha na PC) nevrátili.
    pub fn chyba(&self) -> Option<String> {
        if let Some(Err(e)) = &self.zachovane {
            return Some(e.clone());
        }
        // pamäť `_domov` sa zapisovala a nezapísala – oddiel sa do tabuľky nezapísal (aj pri obyčajnom obraze)
        if let Some(Err(e)) = &self.dalsie {
            return Some(e.clone());
        }
        if self.zo_zdroja == 0 {
            return None;
        }
        match (&self.oddiel, &self.hybrid) {
            (_, Some(Err(e))) | (Err(e), _) => Some(e.clone()),
            _ => None,
        }
    }
}

/// Súbory zdroja pre 2. oddiel (počet) a či je medzi nimi S2 (obraz hybridu a balík `.deb`).
pub fn zdroj_druheho(obraz: &Path) -> (usize, bool) {
    let v = subory_zdroja(obraz).map(|(v, _)| v).unwrap_or_default();
    let s2 = v.iter().any(|p| p.cesta() == crate::obraz_s2::OBRAZ_HYBRIDU)
        && v.iter().any(|p| p.cesta().starts_with(DOPLNKY_NA_DRUHOM) && p.cesta().ends_with(".deb"));
    (v.len(), s2)
}

/// R274 + R278: druhý oddiel FAT32 `ORCHIDEA` cez zvyšok karty a naň `HYBRID/` zo ZIP-u – súbory sa zapíšu a
/// skontrolujú **pred** zápisom záznamu do tabuľky oddielov (Windows oddiel dovtedy nevidí). H165: tým istým zápisom
/// aj súbory z pamäte `dalsie` (pamäť `_domov`). Spoločné pre Zapisovač vo Windows aj skúšku v CI.
#[allow(clippy::too_many_arguments)]
pub fn druhy_oddiel_s_hybridom<D: Read + Write + Seek>(
    disk: &mut D,
    sektorov: u64,
    cislo: u32,
    obraz: &Path,
    dalsie: &[SuborZPamate],
    zaloha: Option<&crate::zachovaj::Zaloha>,
    unix_s: i64,
    priebeh: &mut dyn FnMut(u64, u64),
    synchronizuj: &mut dyn FnMut(&mut D) -> io::Result<()>,
) -> DruhyOddiel {
    use sklenik_korene::oddiel;
    let (zo_zdroja, s2) = zdroj_druheho(obraz);
    let mut na_druhom = NaDruhom::default();
    // H434: 2. oddiel najviac 8 GiB (zvyšok kľúča nepridelený pre budúci MEDIA), ale vždy dosť na súbory zdroja,
    // pamäť `_domov` a zálohu starej karty (H263) – rovnaký výpočet ako `zachovaj::over_miesto_karty`
    let najmenej = oddiel::sektorov_pre_subory(
        subory_zdroja_druheho(obraz)
            .into_iter()
            .map(|(_, n)| n)
            .chain(dalsie.iter().map(|(_, b)| b.len() as u64))
            .chain(zaloha.into_iter().flat_map(|z| z.subory.iter().map(|s| s.dlzka))),
    );
    // H182 (H188 D3): súbory sa nezapísali celé → záznam oddielu sa do tabuľky nezapíše (kartu treba zapísať znova)
    let vysledok = oddiel::vytvor_najmenej(
        disk,
        sektorov,
        najmenej,
        cislo,
        oddiel::MENOVKA_KARTY,
        &mut |d, z| {
            na_druhom = kopiruj_na_druhy(d, z, obraz, dalsie, zaloha, unix_s, &mut *priebeh);
            match (&na_druhom.hybrid, &na_druhom.dalsie, &na_druhom.zachovane) {
                (Some(Err(e)), _, _) | (_, Some(Err(e)), _) | (_, _, Some(Err(e))) => Err(e.clone()),
                _ => Ok(()),
            }
        },
        synchronizuj,
    );
    // záznam v tabuľke oddielov sa nezapísal → súbory na karte nie sú (oddiel nikto neuvidí)
    let dalsie = match (&vysledok, na_druhom.dalsie) {
        (Err(e), Some(_)) => Some(Err(e.clone())),
        (_, d) => d,
    };
    // H263: záloha bola, ale oddiel nevznikol (napr. malá karta) → údaje starej karty na novej nie sú
    let zachovane = match (&vysledok, na_druhom.zachovane, zaloha) {
        (Err(e), _, Some(_)) => Some(Err(e.clone())),
        (_, z, _) => z,
    };
    DruhyOddiel {
        oddiel: vysledok,
        hybrid: na_druhom.hybrid,
        dalsie,
        z_obrazu: na_druhom.z_obrazu,
        zo_zdroja,
        s2: s2 && zo_zdroja > 0,
        zachovane,
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::Cursor;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// Skúšobné dáta – presné bajty, z ktorých sú vypočítané skúšobné toky DEFLATE nižšie (text je historický).
    fn zmes() -> Vec<u8> {
        let mut v: Vec<u8> = (0..3).flat_map(|_| 0..=255u8).collect();
        v.extend(std::iter::repeat_n(0u8, 5000));
        v.extend("SKLENÍK – Chladné RPi. ".repeat(40).as_bytes());
        v
    }

    const DYNAMICKE: &str = "6360646266616563e7e0e4e2e6e1e5e3171014121611151397909492969195935750545256515553d7d0d4d2d6d1d5d33730343236313533b7b0b4b2b6b1b5b37770747276717573f7f0f4f2f6f1f5f30f080c0a0e090d0b8f888c8a8e898d8b4f484c4a4e494d4bcfc8cccacec9cdcb2f282c2a2e292d2bafa8acaaaea9adab6f686c6a6e696d6befe8eceaeee9edeb9f3071d2e42953a74d9f3173d6ec3973e7cd5fb070d1e2254b972d5fb172d5ea356bd7addfb071d3e62d5bb76ddfb173d7ee3d7bf7ed3f70f0d0e123478f1d3f71f2d4e93367cf9dbf70f1d2e52b57af5dbf71f3d6ed3b77efdd7ff0f0d1e3274f9f3d7ff1f2d5eb376fdfbdfff0f1d3e72f5fbf7dfff1f3d7ef3f7ffffd6718f5ffc8f6ff281805a360148c8251300a46c1281805a360148c8251300a46c1281805a380e620d8dbc7d5ef70afb7c2a386c90ace193989297987572a040564ea298c4a8d4a8d4a8d4a61950200";

    /// R278: karta s hybridom z jedného ZIP-u tak ako v Zapisovači – obraz na začiatok riedkeho disku, druhý
    /// oddiel (KORENE) a súbory `HYBRID/` naň; CI potom skontroluje fsck.fat, mtools a jadro (karta-hybrid.yml).
    #[test]
    #[ignore]
    fn karta_s_hybridom_zo_zip() {
        let (Ok(z), Ok(d)) = (std::env::var("SADIC_ZIP"), std::env::var("SADIC_DISK")) else { return };
        let velkost: u64 = std::env::var("SADIC_DISK_B").map_or(64_000_000_000, |v| v.parse().unwrap());
        let mut f = File::open(&z).unwrap();
        let zoznam = polozky(&mut f).unwrap();
        let mut disk =
            std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&d).unwrap();
        disk.set_len(velkost).unwrap();
        let p = vyber_obraz(&zoznam).unwrap().clone();
        rozbal(&mut f, &p, &mut disk).unwrap();
        let mut posledny = (0, 0);
        let d2 = druhy_oddiel_s_hybridom(
            &mut disk,
            velkost / 512,
            0x2780_0001,
            Path::new(&z),
            &[],
            None,
            1_795_966_920,
            &mut |h, n| posledny = (h, n),
            &mut |d| d.sync_all(),
        );
        let zaznam = d2.oddiel.unwrap();
        let (suborov, n) = d2.hybrid.expect("v ZIP-e nie je priečinok HYBRID/").unwrap();
        assert_eq!(posledny, (2 * n, 2 * n), "priebeh (zápis + kontrola čítaním) skončil na 100 %");
        disk.sync_all().unwrap();
        println!("KARTA obraz={} p2_zaciatok={} suborov={suborov} bajtov={n}", p.meno, zaznam.zaciatok);
    }

    /// H182 (H188 D3): kedy karta nie je hotová – súbory zdroja alebo pamäť `_domov` sa nezapísali; malá karta pri
    /// obyčajnom obraze (zdroj bez súborov na 2. oddiel) chyba nie je (ako doteraz).
    #[test]
    fn h182_chyba_druheho_oddielu() {
        let z = sklenik_korene::oddiel::Zaznam::default();
        let v = |oddiel: Result<_, String>, hybrid, dalsie, zo_zdroja| DruhyOddiel {
            oddiel,
            hybrid,
            dalsie,
            z_obrazu: true,
            zo_zdroja,
            s2: false,
            zachovane: None,
        };
        assert_eq!(v(Ok(z), Some(Ok((3, 9))), Some(Ok(1)), 3).chyba(), None);
        assert_eq!(v(Err("malá".into()), None, None, 0).chyba(), None, "obyčajný obraz na malej karte");
        assert_eq!(v(Err("malá".into()), None, None, 2).chyba().as_deref(), Some("malá"));
        assert_eq!(v(Err("x".into()), Some(Err("CRC".into())), None, 2).chyba().as_deref(), Some("CRC"));
        assert_eq!(v(Err("x".into()), None, Some(Err("pamäť".into())), 0).chyba().as_deref(), Some("pamäť"));
        assert_eq!(
            bez_mien_balikov(
                "HYBRID/doplnky/tajna_1.0_arm64.deb: chyba; tajna_1.0_arm64.deb",
                ["HYBRID/doplnky/tajna_1.0_arm64.deb"]
            ),
            "balík S2: chyba; balík S2"
        );
    }

    #[test]
    fn crc32_kontrolna_hodnota() {
        let mut c = Crc32::novy();
        c.pridaj(b"123456789");
        assert_eq!(c.hodnota(), 0xCBF4_3926);
    }

    #[test]
    fn deflate_ulozeny_pevny_a_dynamicky_blok() {
        let mut o = Vec::new();
        rozbal_deflate(&hex("010e00f1ff41686f6a204f5243484944454121"), &mut o).unwrap();
        assert_eq!(o, b"Ahoj ORCHIDEA!");
        let mut o = Vec::new();
        rozbal_deflate(&hex("0bf6f671f53bdcebadf0a861b28273464e624adee1950a4101997a0ac143490a00"), &mut o)
            .unwrap();
        assert_eq!(o, &"SKLENÍK – Chladné RPi. ".repeat(40).as_bytes()[..200]);
        let mut o = Vec::new();
        let (n, crc) = rozbal_deflate(&hex(DYNAMICKE), &mut o).unwrap();
        assert_eq!(o, zmes());
        assert_eq!((n, crc), (6848, 0x8f62_5d2a));
        // poškodené údaje sa odhalia, nespadne to
        let mut zle = hex(DYNAMICKE);
        zle.truncate(100);
        assert!(rozbal_deflate(&zle, &mut Vec::new()).is_err());
        assert!(rozbal_deflate(&[0xFF; 8], &mut Vec::new()).is_err());
    }

    /// **A H442:** nové mená obrazu z GitHubu (`orchidea-obraz…`) aj staré (`sklenik-rpi…`); iné ZIP-y ORCHIDEA nie.
    #[test]
    fn h442_mena_obrazu() {
        for m in [
            "orchidea-obraz.zip",
            "orchidea-obraz.img",
            "orchidea-obraz-hybrid.zip",
            "orchidea-obraz-allwinner.img",
            "sklenik-rpi.zip",
            "sklenik-rpi.img",
            "sklenik-rpi-hybrid.zip",
        ] {
            assert!(je_meno_stiahnuteho_obrazu(m), "{m}");
        }
        for m in [
            "orchidea-zapisovac-windows.zip",
            "orchidea-zapis-windows.zip",
            "orchidea-pohlad-windows.zip",
            "orchidea-aktualizacia-aarch64.zip",
            "orchidea-obraz.txt",
            "obraz.img",
        ] {
            assert!(!je_meno_stiahnuteho_obrazu(m), "{m}");
        }
        let polozka = |meno: &str| Polozka {
            meno: meno.into(),
            metoda: 0,
            crc: 0,
            zbalene: 0,
            velkost: 0,
            posun_hlavicky: 0,
        };
        for meno in ["obraz/orchidea-obraz.img", "obraz/sklenik-rpi.img"] {
            let p = [polozka("x/skuska.img"), polozka(meno)];
            assert_eq!(vyber_obraz(&p).unwrap().meno, meno);
        }
    }

    const ZIP: &str = "504b03041400000000000000735dc5683f8f03000000030000000d00000071656d752d727069332e6c6f676c6f67504b03041400000008000000735d2a5d628f5d010000c01a0000150000006f6272617a2f736b6c656e696b2d7270692e696d67";
    const ZIP_KONIEC: &str = "504b010214031400000000000000735dc5683f8f03000000030000000d000000000000000000000080010000000071656d752d727069332e6c6f67504b010214031400000008000000735d2a5d628f5d010000c01a000015000000000000000000000080012e0000006f6272617a2f736b6c656e696b2d7270692e696d67504b050600000000020002007e000000be0100000000";

    #[test]
    fn zip_najde_a_rozbali_obraz() {
        let data = hex(&format!("{ZIP}{DYNAMICKE}{ZIP_KONIEC}"));
        let mut f = Cursor::new(data.clone());
        let p = polozky(&mut f).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].meno, "qemu-rpi3.log");
        let obraz = vyber_obraz(&p).unwrap();
        assert_eq!(obraz.meno, "obraz/sklenik-rpi.img");
        assert_eq!((obraz.metoda, obraz.velkost), (8, 6848));
        let mut o = Vec::new();
        assert_eq!(rozbal(&mut f, obraz, &mut o).unwrap(), 6848);
        assert_eq!(o, zmes());
        // uložená položka
        let mut o = Vec::new();
        rozbal(&mut f, &p[0], &mut o).unwrap();
        assert_eq!(o, b"log");
        // zmenený bajt v údajoch → nesedí CRC alebo kód
        let mut zle = data;
        zle[200] ^= 0x10;
        let mut f = Cursor::new(zle);
        let p = polozky(&mut f).unwrap();
        assert!(rozbal(&mut f, vyber_obraz(&p).unwrap(), &mut Vec::new()).is_err());
        assert!(polozky(&mut Cursor::new(b"nie je zip".to_vec())).is_err());
    }
}

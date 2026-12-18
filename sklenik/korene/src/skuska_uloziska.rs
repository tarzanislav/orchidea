//! **H317 – spoločná skúška úložiska** (SD karta, USB kľúč, čítačka): falošná kapacita, rýchlosť, zapisovateľnosť
//! a registre karty SD (CID, CSD). Používa ju Hýfa (`HYFA_ULOZISKO`, len voľné miesto dátovej časti) aj klon karty
//! H318 (cieľ pred zápisom). Logika falošnej kapacity je prenesená zo Zapisovača (`sklenik/sadic/src/kontrola.rs`)
//! – miesta rovnomerne po oblasti, **tesne okolo mocnín dvoch** (tam falošné radiče kapacitu zvyčajne lámu) a
//! posledný blok; najprv sa zapíšu všetky vzorky a až potom sa čítajú (vzorka zapísaná neskôr na zabalenú adresu
//! prepíše skoršiu – čítanie to odhalí).
//!
//! Čistá logika nad `Read + Write + Seek` – bez hardvéru, skúša sa na pamäti. **Volajúci** zodpovedá za to, aby
//! čítanie išlo z média, nie z vyrovnávacej pamäte jadra: `flush()` jeho zariadenia musí zapísať na médium a
//! vyrovnávaciu pamäť zahodiť (fdatasync + `POSIX_FADV_DONTNEED`), alebo je zariadenie otvorené s `O_DIRECT`
//! (vyrovnávacie polia sú tu zarovnané na 4096 B).
//!
//! Registre karty SD podľa **SD Specifications Part 1 Physical Layer Simplified Specification** (SD Association,
//! verzia 9.10, kap. 5.2 CID a 5.3 CSD verzia 1.0, 2.0 a 3.0). Linux ich dáva v `/sys/block/mmcblkN/device/cid`
//! a `csd` ako 32 šestnástkových číslic (bit 127 prvý).

use orchidea_jadro::nahoda::Nahoda;
use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::time::{Duration, Instant};

pub const MIB: u64 = 1 << 20;
/// Značka vzoru (odlíšená od značky Zapisovača – pozostatok jednej skúšky nepomýli druhú).
pub const ZNACKA: &[u8; 16] = b"ORCHIDEA-SKUSKA\0";
/// Zarovnanie vyrovnávacích polí (O_DIRECT).
const ZAROVNANIE: usize = 4096;

// ------------------------------------------------------------------ registre karty SD

/// Register CID karty SD (identifikácia).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cid {
    /// výrobca (MID) – číslo pridelené SD Association
    pub vyrobca: u8,
    /// OEM/aplikácia (OID) – dva znaky ASCII
    pub oem: String,
    /// meno výrobku (PNM) – päť znakov ASCII
    pub meno: String,
    /// revízia (PRV) – „n.m“
    pub revizia: (u8, u8),
    /// sériové číslo (PSN)
    pub seriove: u32,
    /// dátum výroby (rok, mesiac)
    pub vyrobena: (u16, u8),
}

/// Register CSD karty SD (vlastnosti).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Csd {
    /// verzia štruktúry CSD: 1 (SDSC), 2 (SDHC/SDXC), 3 (SDUC)
    pub verzia: u8,
    /// kapacita v bajtoch podľa CSD
    pub kapacita: u64,
    /// trvalá ochrana proti zápisu (PERM_WRITE_PROTECT)
    pub trvalo_len_citanie: bool,
    /// dočasná ochrana proti zápisu (TMP_WRITE_PROTECT)
    pub docasne_len_citanie: bool,
}

fn hex128(t: &str) -> Option<u128> {
    let t = t.trim();
    (t.len() == 32).then(|| u128::from_str_radix(t, 16).ok()).flatten()
}

/// Bity `[hore:dole]` registra (vrátane oboch).
fn bity(r: u128, hore: u32, dole: u32) -> u128 {
    (r >> dole) & ((1u128 << (hore - dole + 1)) - 1)
}

fn ascii(r: u128, hore: u32, znakov: u32) -> String {
    (0..znakov)
        .map(|i| bity(r, hore - 8 * i, hore - 8 * i - 7) as u8)
        .map(|b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '?' })
        .collect::<String>()
        .trim()
        .to_string()
}

/// CID karty SD zo `sysfs` (32 šestnástkových číslic).
pub fn cid(hex: &str) -> Option<Cid> {
    let r = hex128(hex)?;
    let mdt = bity(r, 19, 8) as u16;
    Some(Cid {
        vyrobca: bity(r, 127, 120) as u8,
        oem: ascii(r, 119, 2),
        meno: ascii(r, 103, 5),
        revizia: (bity(r, 63, 60) as u8, bity(r, 59, 56) as u8),
        seriove: bity(r, 55, 24) as u32,
        vyrobena: (2000 + (mdt >> 4), (mdt & 0xF) as u8),
    })
}

/// CSD karty SD zo `sysfs`: kapacita podľa verzie štruktúry a ochrana proti zápisu.
pub fn csd(hex: &str) -> Option<Csd> {
    let r = hex128(hex)?;
    let verzia = bity(r, 127, 126) as u8 + 1;
    let kapacita = match verzia {
        1 => {
            // (C_SIZE + 1) · 2^(C_SIZE_MULT + 2) · 2^READ_BL_LEN
            let c_size = bity(r, 73, 62) as u64;
            let mult = bity(r, 49, 47) as u32;
            let bl_len = bity(r, 83, 80) as u32;
            (c_size + 1) << (mult + 2 + bl_len)
        }
        // (C_SIZE + 1) · 512 KiB – verzia 2.0 má C_SIZE 22 bitov, 3.0 (SDUC) 28 bitov
        2 => (bity(r, 69, 48) as u64 + 1) * 512 * 1024,
        3 => (bity(r, 75, 48) as u64 + 1) * 512 * 1024,
        _ => return None,
    };
    Some(Csd {
        verzia,
        kapacita,
        trvalo_len_citanie: bity(r, 13, 13) == 1,
        docasne_len_citanie: bity(r, 12, 12) == 1,
    })
}

// ------------------------------------------------------------------ vzor a miesta skúšky

/// Blok vzoru pre miesto `poloha`: značka, poloha, semeno a pseudonáhodné bajty. Poloha je v každom bloku –
/// blok prečítaný z inej adresy (zabalenie) sa pozná.
pub fn vzor(semeno: u64, poloha: u64, buf: &mut [u8]) {
    let mut n = Nahoda::zo_semienka(semeno ^ poloha.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    for c in buf.chunks_mut(8) {
        let v = n.dalsie().to_le_bytes();
        c.copy_from_slice(&v[..c.len()]);
    }
    if buf.len() >= 32 {
        buf[..16].copy_from_slice(ZNACKA);
        buf[16..24].copy_from_slice(&poloha.to_le_bytes());
        buf[24..32].copy_from_slice(&semeno.to_le_bytes());
    }
}

/// Miesta skúšky v oblasti `[od, do_)` (zarovnané na `blok`): `rovnomerne` miest po celej oblasti, tesne okolo
/// mocnín dvoch od 16 MiB (absolútne adresy – tam lámu falošné radiče) a posledný blok. Vzostupne, bez opakovaní.
pub fn body_skusky(od: u64, do_: u64, blok: u64, rovnomerne: u64) -> Vec<u64> {
    let blok = blok.max(512);
    let prvy = od.div_ceil(blok) * blok;
    if do_ < prvy + blok {
        return Vec::new();
    }
    let posledny = (do_ / blok - 1) * blok;
    let dlzka = do_ - prvy;
    let mut v = Vec::new();
    for i in 0..rovnomerne {
        v.push(prvy + (dlzka / rovnomerne.max(1) * i) / blok * blok);
    }
    let mut m = 16 * MIB;
    while m < do_ {
        for p in [m.saturating_sub(blok), m, m + blok] {
            if (prvy..=posledny).contains(&p) && p % blok == 0 {
                v.push(p);
            }
        }
        m *= 2;
    }
    v.push(posledny);
    v.sort_unstable();
    v.dedup();
    v
}

/// Vyrovnávacie pole zarovnané na 4096 B (pre O_DIRECT) – bez `unsafe`: väčší vektor a zarovnaný výrez.
struct Pole {
    v: Vec<u8>,
    od: usize,
    n: usize,
}

impl Pole {
    fn nove(n: usize) -> Pole {
        let v = vec![0u8; n + ZAROVNANIE];
        let od = (ZAROVNANIE - v.as_ptr() as usize % ZAROVNANIE) % ZAROVNANIE;
        Pole { v, od, n }
    }
    fn s(&mut self) -> &mut [u8] {
        &mut self.v[self.od..self.od + self.n]
    }
}

// ------------------------------------------------------------------ falošná kapacita

/// Výsledok skúšky falošnej kapacity (adresy v súradniciach zariadenia `D`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kapacita {
    /// koniec skúšanej oblasti (pri celom disku = hlásená kapacita)
    pub hlasena: u64,
    /// po túto adresu všetko sedí (pri falošnom médiu menej – zaokrúhlené nadol na 16 MiB)
    pub overene_do: u64,
    pub vzoriek: u64,
    pub zlych: u64,
    /// blok sa prečítal z inej adresy (typické pre falošnú kapacitu)
    pub zabalenych: u64,
    /// prvá adresa, ktorá nemá vlastnú bunku (zabalenie alebo strata)
    pub prvy_zly: Option<u64>,
    /// prvé zrkadlo: (adresa, z ktorej adresy sme prečítali vzor)
    pub zrkadlo: Option<(u64, u64)>,
}

impl Kapacita {
    /// Skutočná kapacita (po prvú zlú adresu, zaokrúhlené nadol na 16 MiB).
    pub fn skutocna(&self) -> u64 {
        self.overene_do
    }

    /// Falošná kapacita – rovnaký prah ako Zapisovač: skutočná + 16 MiB ≤ hlásená.
    pub fn falosna(&self, hlasena: u64) -> bool {
        self.overene_do + 16 * MIB <= hlasena
    }

    /// Bez zlých vzoriek.
    pub fn v_poriadku(&self) -> bool {
        self.zlych == 0
    }
}

/// Zber pozorovaní pri čítaní (adresy vzostupne) – zjednotenie adries zdieľajúcich bunku a súvislá strata.
#[derive(Default)]
struct Zber {
    skusanych: u64,
    chybnych: u64,
    zabalenych: u64,
    rodic: BTreeMap<u64, u64>,
    prvy_odpad: Option<u64>,
    za_odpadom: u64,
    odpadu: u64,
    zrkadlo: Option<(u64, u64)>,
}

impl Zber {
    fn koren(&mut self, x: u64) -> u64 {
        let mut r = x;
        while let Some(&p) = self.rodic.get(&r) {
            if p == r {
                break;
            }
            r = p;
        }
        let mut y = x;
        while let Some(&p) = self.rodic.get(&y) {
            if p == r {
                break;
            }
            self.rodic.insert(y, r);
            y = p;
        }
        r
    }

    fn spoj(&mut self, a: u64, b: u64) {
        self.rodic.entry(a).or_insert(a);
        self.rodic.entry(b).or_insert(b);
        let (ra, rb) = (self.koren(a), self.koren(b));
        if ra != rb {
            self.rodic.insert(ra.max(rb), ra.min(rb));
        }
    }

    fn posud(&mut self, m: u64, b: &[u8], ocakavany: &[u8]) {
        self.skusanych += 1;
        if self.prvy_odpad.is_some() {
            self.za_odpadom += 1;
        }
        if b == ocakavany {
            return;
        }
        self.chybnych += 1;
        let q = u64::from_le_bytes(b[16..24].try_into().unwrap_or([0; 8]));
        if &b[..16] == ZNACKA && q != m && b[24..32] == ocakavany[24..32] {
            self.zabalenych += 1;
            self.zrkadlo.get_or_insert((m, q));
            if self.rodic.len() < 2_000_000 {
                self.spoj(m, q);
            }
        } else {
            if self.prvy_odpad.is_none() {
                self.prvy_odpad = Some(m);
                self.za_odpadom = 1;
            }
            self.odpadu += 1;
        }
    }

    /// Najnižšia adresa bez vlastnej bunky: v skupine zdieľajúcej bunku je skutočná len najnižšia; smetie od istej
    /// adresy po koniec (≥ 90 % vzoriek) = stratená kapacita.
    fn prva_falosna(&mut self) -> Option<u64> {
        let kluce: Vec<u64> = self.rodic.keys().copied().collect();
        let mut skupiny: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for k in kluce {
            let r = self.koren(k);
            skupiny.entry(r).or_default().push(k);
        }
        let zo_zabalenia = skupiny
            .values_mut()
            .filter(|s| s.len() > 1)
            .map(|s| {
                s.sort_unstable();
                s[1]
            })
            .min();
        let zo_straty =
            self.prvy_odpad.filter(|_| self.odpadu >= 3 && self.odpadu * 10 >= self.za_odpadom * 9);
        match (zo_zabalenia, zo_straty) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
}

fn prerusene() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "skúška úložiska prerušená")
}

fn citaj_na<D: Read + Seek>(d: &mut D, poloha: u64, buf: &mut [u8]) -> io::Result<()> {
    d.seek(SeekFrom::Start(poloha))?;
    d.read_exact(buf)
}

fn zapis_na<D: Write + Seek>(d: &mut D, poloha: u64, buf: &[u8]) -> io::Result<()> {
    d.seek(SeekFrom::Start(poloha))?;
    d.write_all(buf)
}

/// Skúška falošnej kapacity v oblasti `[od, do_)`: [`body_skusky`] (`pocet` rovnomerne + mocniny dvoch + koniec),
/// blok `blok` (násobok 512). Pozri [`falosna_kapacita_v_bodoch`].
#[allow(clippy::too_many_arguments)]
pub fn falosna_kapacita<D: Read + Write + Seek>(
    d: &mut D,
    od: u64,
    do_: u64,
    blok: u64,
    pocet: usize,
    semeno: u64,
    zachovaj_obsah: bool,
    pokracuj: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<Kapacita> {
    let body = body_skusky(od, do_, blok, pocet as u64);
    falosna_kapacita_v_bodoch(d, &body, do_, blok, semeno, zachovaj_obsah, pokracuj)
}

/// Skúška falošnej kapacity v daných miestach (vzostupne, zarovnané na `blok`): pri `zachovaj_obsah` najprv
/// prečíta pôvodný obsah, potom zapíše **všetky** vzorky, `flush`, prečíta ich a porovná, a pôvodný obsah vráti
/// (aj pri chybe čítania). `pokracuj(hotovo, spolu)` sa volá po každej vzorke (zápis aj čítanie: spolu = 2 · miest);
/// `false` = zastaví (vrátenie obsahu sa ešte urobí) a vráti chybu `Interrupted`. `hlasena` = koniec oblasti.
pub fn falosna_kapacita_v_bodoch<D: Read + Write + Seek>(
    d: &mut D,
    body: &[u64],
    hlasena: u64,
    blok: u64,
    semeno: u64,
    zachovaj_obsah: bool,
    pokracuj: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<Kapacita> {
    let b = blok.max(512) as usize;
    let spolu = 2 * body.len() as u64;
    let mut buf = Pole::nove(b);
    let mut povodne: Vec<Vec<u8>> = Vec::new();
    if zachovaj_obsah {
        for &m in body {
            citaj_na(d, m, buf.s())?;
            povodne.push(buf.s().to_vec());
        }
    }
    // zápis všetkých vzoriek, potom až čítanie
    let mut zapisanych = 0usize;
    let mut vysledok: io::Result<Kapacita> = (|| {
        for (i, &m) in body.iter().enumerate() {
            vzor(semeno, m, buf.s());
            zapis_na(d, m, buf.s())?;
            zapisanych = i + 1;
            if !pokracuj(i as u64 + 1, spolu) {
                return Err(prerusene());
            }
        }
        d.flush()?;
        let mut z = Zber::default();
        let mut ocakavany = vec![0u8; b];
        for (i, &m) in body.iter().enumerate() {
            citaj_na(d, m, buf.s())?;
            vzor(semeno, m, &mut ocakavany);
            z.posud(m, buf.s(), &ocakavany);
            if !pokracuj(body.len() as u64 + i as u64 + 1, spolu) {
                return Err(prerusene());
            }
        }
        let prvy_zly = z.prva_falosna();
        Ok(Kapacita {
            hlasena,
            overene_do: prvy_zly.map_or(hlasena, |m| m / (16 * MIB) * (16 * MIB)),
            vzoriek: z.skusanych,
            zlych: z.chybnych,
            zabalenych: z.zabalenych,
            prvy_zly,
            zrkadlo: z.zrkadlo,
        })
    })();
    if zachovaj_obsah && zapisanych > 0 {
        let mut vratene = Ok(());
        for (&m, p) in body.iter().zip(&povodne).take(zapisanych) {
            buf.s().copy_from_slice(p);
            if let Err(e) = zapis_na(d, m, buf.s()) {
                vratene = Err(e);
            }
        }
        let vratene = vratene.and_then(|()| d.flush());
        if let (Ok(_), Err(e)) = (&vysledok, vratene) {
            vysledok = Err(io::Error::other(format!("vrátenie pôvodného obsahu: {e}")));
        }
    }
    vysledok
}

// ------------------------------------------------------------------ rýchlosť a zapisovateľnosť

/// Rýchlosť v MB/s (10⁶ B/s).
pub fn rychlost_mbs(bajtov: u64, trvanie: Duration) -> f64 {
    bajtov as f64 / 1e6 / trvanie.as_secs_f64().max(1e-6)
}

/// Súvislé čítanie `dlzka` bajtov od `od` po blokoch `blok` – trvanie. `pokracuj(hotovo, spolu)` po každom bloku.
pub fn zmeraj_citanie<D: Read + Seek>(
    d: &mut D,
    od: u64,
    dlzka: u64,
    blok: u64,
    pokracuj: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<Duration> {
    let b = blok.max(512) as usize;
    let mut buf = Pole::nove(b);
    let t = Instant::now();
    d.seek(SeekFrom::Start(od))?;
    let mut p = 0u64;
    while p < dlzka {
        let n = (dlzka - p).min(b as u64) as usize;
        d.read_exact(&mut buf.s()[..n])?;
        p += n as u64;
        if !pokracuj(p, dlzka) {
            return Err(prerusene());
        }
    }
    Ok(t.elapsed())
}

/// Súvislý zápis vzoru `dlzka` bajtov od `od` po blokoch `blok` vrátane `flush` – trvanie. Prepíše obsah!
/// (Volajúci zapisuje len tam, kde smie – napr. dočasný súbor na dátovej časti alebo cieľ klonu pred zápisom.)
pub fn zmeraj_zapis<D: Write + Seek>(
    d: &mut D,
    od: u64,
    dlzka: u64,
    blok: u64,
    semeno: u64,
    pokracuj: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<Duration> {
    let b = blok.max(512) as usize;
    let mut buf = Pole::nove(b);
    let t = Instant::now();
    d.seek(SeekFrom::Start(od))?;
    let mut p = 0u64;
    while p < dlzka {
        let n = (dlzka - p).min(b as u64) as usize;
        vzor(semeno, od + p, &mut buf.s()[..n]);
        d.write_all(&buf.s()[..n])?;
        p += n as u64;
        if !pokracuj(p, dlzka) {
            return Err(prerusene());
        }
    }
    d.flush()?;
    Ok(t.elapsed())
}

/// Dá sa na médium zapisovať?
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zapis {
    Ano,
    /// zápis prešiel bez chyby, ale médium vrátilo pôvodný obsah (karta na konci života prejde do čítania)
    /// alebo zápis odmietlo ako len na čítanie
    LenCitanie,
    Chyba(String),
}

/// Skúška zapisovateľnosti jedného bloku na `poloha`: vzor, `flush`, spätné čítanie; pri `zachovaj_obsah` sa
/// pôvodný obsah vráti.
pub fn zapisovatelnost<D: Read + Write + Seek>(
    d: &mut D,
    poloha: u64,
    blok: u64,
    semeno: u64,
    zachovaj_obsah: bool,
) -> Zapis {
    let b = blok.max(512) as usize;
    let mut buf = Pole::nove(b);
    let povodny = if zachovaj_obsah {
        match citaj_na(d, poloha, buf.s()) {
            Ok(()) => Some(buf.s().to_vec()),
            Err(e) => return Zapis::Chyba(format!("čítanie: {e}")),
        }
    } else {
        None
    };
    vzor(semeno, poloha, buf.s());
    let ocakavany = buf.s().to_vec();
    let vysledok = match zapis_na(d, poloha, buf.s()).and_then(|()| d.flush()) {
        Err(e) if e.raw_os_error() == Some(30) || e.kind() == io::ErrorKind::PermissionDenied => {
            return Zapis::LenCitanie;
        }
        Err(e) => return Zapis::Chyba(format!("zápis: {e}")),
        Ok(()) => match citaj_na(d, poloha, buf.s()) {
            Err(e) => Zapis::Chyba(format!("spätné čítanie: {e}")),
            Ok(()) if buf.s() == ocakavany.as_slice() => Zapis::Ano,
            Ok(()) if povodny.as_deref() == Some(&*buf.s()) => Zapis::LenCitanie,
            Ok(()) => Zapis::Chyba("prečítané iné dáta".into()),
        },
    };
    if let Some(p) = povodny {
        buf.s().copy_from_slice(&p);
        if let Err(e) = zapis_na(d, poloha, buf.s()).and_then(|()| d.flush()) {
            return Zapis::Chyba(format!("vrátenie pôvodného obsahu: {e}"));
        }
    }
    vysledok
}

impl Zapis {
    pub fn slovo(&self) -> &'static str {
        match self {
            Zapis::Ano => "ano",
            Zapis::LenCitanie => "len_citanie",
            Zapis::Chyba(_) => "chyba",
        }
    }
}

/// Časť riadku denníka `kluc=hodnota` o falošnej kapacite (bez medzier v hodnotách).
pub fn riadok_kapacity(k: &Kapacita) -> String {
    format!(
        "falosna={} overene_mib={} vzoriek={} zlych={} zabalenych={}{}",
        if k.falosna(k.hlasena) { "ano" } else { "nie" },
        k.overene_do / MIB,
        k.vzoriek,
        k.zlych,
        k.zabalenych,
        k.zrkadlo.map_or(String::new(), |(a, b)| format!(" zrkadlo_mib={}->{}", a / MIB, b / MIB))
    )
}

// ------------------------------------------------------------------ voľné miesto oddielu FAT

/// Najväčšia tabuľka FAT, ktorú čítame (bajtov jednej kópie).
const NAJVIAC_FAT_B: u64 = 64 * MIB;

/// Voľné úseky oddielu FAT (bajty od začiatku oddielu, `[od, do)`, vzostupne): klaster je voľný, len keď je voľný
/// **vo všetkých kópiách** tabuľky FAT. Len čítanie. Chyba pri neplatnom bloku parametrov alebo tabuľke nad 64 MiB.
/// Hýfa skúša falošnú kapacitu a rýchlosť zápisu len tu (a aj tu vráti pôvodný obsah).
pub fn volne_useky_fat<D: Read + Seek>(d: &mut D) -> io::Result<Vec<(u64, u64)>> {
    let mut bs = [0u8; 512];
    citaj_na(d, 0, &mut bs)?;
    let g = crate::kontrola_fat::Geometria::zo_sektora(&bs)?;
    if g.fat_b() > NAJVIAC_FAT_B {
        return Err(io::Error::other("tabuľka FAT nad 64 MiB"));
    }
    let mut kopie = Vec::new();
    for k in 0..g.kopii.min(2) {
        let mut t = vec![0u8; g.fat_b() as usize];
        citaj_na(d, g.fat_od(k), &mut t)?;
        kopie.push(t);
    }
    let mut useky: Vec<(u64, u64)> = Vec::new();
    // záznamy, ktoré sa do tabuľky naozaj zmestia (poškodený blok parametrov nesmie čítať mimo)
    let v_tabulke = g.fat_b() * 8 / u64::from(g.sirka.max(12)) - 1;
    for k in 2..(g.klastrov + 2).min(v_tabulke) {
        if !kopie.iter().all(|t| crate::kontrola_fat::zaznam_fat(g.sirka, t, k) == 0) {
            continue;
        }
        let (od, do_) = (g.klaster_od(k), g.klaster_od(k) + g.klaster_b());
        match useky.last_mut() {
            Some(u) if u.1 == od => u.1 = do_,
            _ => useky.push((od, do_)),
        }
    }
    Ok(useky)
}

/// Miesta skúšky len vo voľných úsekoch: [`body_skusky`] nad absolútnou oblasťou oddielu (`zaciatok` = bajt
/// začiatku oddielu na disku – mocniny dvoch platia pre celý disk), ponechajú sa tie, ktorých celý blok leží vo
/// voľnom úseku; vrátené polohy sú **od začiatku oddielu**.
pub fn body_vo_volnom(
    useky: &[(u64, u64)],
    zaciatok: u64,
    velkost: u64,
    blok: u64,
    rovnomerne: u64,
) -> Vec<u64> {
    let blok = blok.max(512);
    let mut body = body_skusky(zaciatok, zaciatok + velkost, blok, rovnomerne);
    // rovnomerne len vo voľnom mieste, ak ich v oddiele vyšlo málo (plný oddiel)
    for &(od, do_) in useky {
        if do_ - od >= blok {
            body.push(zaciatok + od.div_ceil(blok) * blok);
        }
    }
    let mut v: Vec<u64> = body
        .into_iter()
        .filter(|&a| a >= zaciatok)
        .map(|a| a - zaciatok)
        .filter(|&r| {
            let i = useky.partition_point(|u| u.1 <= r);
            useky.get(i).is_some_and(|&(od, do_)| od <= r && r + blok <= do_)
        })
        .collect();
    v.sort_unstable();
    v.dedup();
    // najviac 2 · rovnomerne vzoriek (rovnomerne vybrané)
    let najviac = (2 * rovnomerne).max(1) as usize;
    if v.len() > najviac {
        let krok = v.len() as f64 / najviac as f64;
        v = (0..najviac).map(|i| v[(i as f64 * krok) as usize]).collect();
    }
    v
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::Cursor;

    /// Falošné médium: hlási `hlasena`, adresy sa zabalia po skutočnej veľkosti pamäte.
    struct Falosne {
        d: Vec<u8>,
        hlasena: u64,
        p: u64,
    }

    impl Read for Falosne {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.d.len() as u64;
            for (i, b) in buf.iter_mut().enumerate() {
                *b = self.d[((self.p + i as u64) % n) as usize];
            }
            self.p += buf.len() as u64;
            Ok(buf.len())
        }
    }
    impl Write for Falosne {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let n = self.d.len() as u64;
            for (i, b) in buf.iter().enumerate() {
                self.d[((self.p + i as u64) % n) as usize] = *b;
            }
            self.p += buf.len() as u64;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Seek for Falosne {
        fn seek(&mut self, s: SeekFrom) -> io::Result<u64> {
            if let SeekFrom::Start(p) = s {
                self.p = p;
            }
            let _ = self.hlasena;
            Ok(self.p)
        }
    }

    /// Médium na konci života: zápis prejde, obsah sa nezmení.
    struct LenCitanie(Cursor<Vec<u8>>);
    impl Read for LenCitanie {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }
    impl Write for LenCitanie {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.seek(SeekFrom::Current(buf.len() as i64))?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Seek for LenCitanie {
        fn seek(&mut self, s: SeekFrom) -> io::Result<u64> {
            self.0.seek(s)
        }
    }

    #[test]
    fn cid_a_csd_karty_sd() {
        // SanDisk (MID 0x03, OID „SD“, PNM „SC32G“, PRV 8.0, PSN 0x12345678, 2023/04)
        let c = cid("03534453433332478012345678017401").expect("cid");
        assert_eq!(c.vyrobca, 3);
        assert_eq!(c.oem, "SD");
        assert_eq!(c.meno, "SC32G");
        assert_eq!(c.revizia, (8, 0));
        assert_eq!(c.seriove, 0x1234_5678);
        assert_eq!(c.vyrobena, (2023, 4));
        // CSD 2.0: C_SIZE = 0xED37 → (0xED37 + 1) · 512 KiB ≈ 31,1 GB
        let mut r: u128 = 1 << 126;
        r |= 0xED37u128 << 48;
        let s = csd(&format!("{r:032x}")).expect("csd");
        assert_eq!(s.verzia, 2);
        assert_eq!(s.kapacita, (0xED37 + 1) * 512 * 1024);
        assert!(!s.trvalo_len_citanie && !s.docasne_len_citanie);
        // CSD 1.0: C_SIZE 4095, MULT 7, READ_BL_LEN 10 → 4096 · 512 · 1024 = 2 GiB; trvalá ochrana
        let mut r: u128 = 0;
        r |= 10u128 << 80;
        r |= 4095u128 << 62;
        r |= 7u128 << 47;
        r |= 1u128 << 13;
        let s = csd(&format!("{r:032x}")).expect("csd v1");
        assert_eq!((s.verzia, s.kapacita), (1, 2 << 30));
        assert!(s.trvalo_len_citanie);
        assert!(cid("xyz").is_none() && csd("").is_none());
    }

    #[test]
    fn body_su_v_oblasti_a_okolo_mocnin_dvoch() {
        let b = body_skusky(0, 64 << 30, 4096, 256);
        assert!(b.len() > 256);
        assert_eq!(*b.last().unwrap(), (64 << 30) - 4096);
        assert!(b.contains(&(32 << 30)) && b.contains(&((32 << 30) - 4096)));
        assert!(b.windows(2).all(|w| w[0] < w[1]));
        // len oblasť dátovej časti
        let b = body_skusky(5 << 30, 30 << 30, 4096, 64);
        assert!(b.iter().all(|&m| (5u64 << 30..30u64 << 30).contains(&m) && m % 4096 == 0));
        assert!(b.contains(&(16 << 30)));
        assert!(body_skusky(100, 200, 4096, 8).is_empty());
    }

    #[test]
    fn spravne_medium_prejde_a_obsah_ostane() {
        let povodne: Vec<u8> = (0..(64 * MIB) as usize).map(|i| (i % 251) as u8).collect();
        let mut d = Cursor::new(povodne.clone());
        let mut volani = 0;
        let k = falosna_kapacita(&mut d, 0, 64 * MIB, 4096, 64, 7, true, &mut |_, _| {
            volani += 1;
            true
        })
        .expect("skúška");
        assert!(k.v_poriadku() && !k.falosna(64 * MIB), "{k:?}");
        assert_eq!(k.skutocna(), 64 * MIB);
        assert!(volani > 64);
        assert!(d.get_ref() == &povodne, "obsah sa musí vrátiť");
        assert!(riadok_kapacity(&k).starts_with("falosna=nie"));
    }

    #[test]
    fn falosne_medium_sa_odhali() {
        // hlási 1 GiB, má 128 MiB
        let mut f = Falosne { d: vec![0; (128 * MIB) as usize], hlasena: 1 << 30, p: 0 };
        let k = falosna_kapacita(&mut f, 0, 1 << 30, 4096, 128, 9, false, &mut |_, _| true).expect("skúška");
        assert!(k.falosna(1 << 30), "{k:?}");
        assert!(k.zabalenych > 0 && k.zrkadlo.is_some());
        assert!(k.skutocna() <= 128 * MIB && k.skutocna() >= 64 * MIB, "skutočná {}", k.skutocna());
        assert!(riadok_kapacity(&k).contains("falosna=ano"));
    }

    #[test]
    fn prerusenie_vrati_obsah() {
        let povodne = vec![0x5Au8; (32 * MIB) as usize];
        let mut d = Cursor::new(povodne.clone());
        let e = falosna_kapacita(&mut d, 0, 32 * MIB, 4096, 32, 1, true, &mut |h, _| h < 5).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Interrupted);
        assert!(d.get_ref() == &povodne);
    }

    #[test]
    fn rychlost_a_zapisovatelnost() {
        let mut d = Cursor::new(vec![0u8; (4 * MIB) as usize]);
        let t = zmeraj_zapis(&mut d, 0, 2 * MIB, 65536, 3, &mut |_, _| true).expect("zápis");
        let c = zmeraj_citanie(&mut d, 0, 2 * MIB, 65536, &mut |_, _| true).expect("čítanie");
        assert!(rychlost_mbs(2 * MIB, t) > 0.0 && rychlost_mbs(2 * MIB, c) > 0.0);
        assert!((rychlost_mbs(10_000_000, Duration::from_secs(2)) - 5.0).abs() < 1e-9);
        let pred = d.get_ref().clone();
        assert_eq!(zapisovatelnost(&mut d, 4096, 4096, 5, true), Zapis::Ano);
        assert!(d.get_ref() == &pred);
        let mut l = LenCitanie(Cursor::new(vec![1u8; 1 << 16]));
        assert_eq!(zapisovatelnost(&mut l, 0, 4096, 5, true), Zapis::LenCitanie);
        assert_eq!(Zapis::LenCitanie.slovo(), "len_citanie");
    }

    /// Riedky disk (sektory v mape) – FAT32 bez stoviek MB v pamäti.
    #[derive(Default)]
    struct Riedky {
        s: BTreeMap<u64, Vec<u8>>,
        p: u64,
    }
    impl Read for Riedky {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            for (i, b) in buf.iter_mut().enumerate() {
                let a = self.p + i as u64;
                *b = self.s.get(&(a / 512)).map_or(0, |x| x[(a % 512) as usize]);
            }
            self.p += buf.len() as u64;
            Ok(buf.len())
        }
    }
    impl Write for Riedky {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            for (i, b) in buf.iter().enumerate() {
                let a = self.p + i as u64;
                self.s.entry(a / 512).or_insert_with(|| vec![0; 512])[(a % 512) as usize] = *b;
            }
            self.p += buf.len() as u64;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Seek for Riedky {
        fn seek(&mut self, s: SeekFrom) -> io::Result<u64> {
            if let SeekFrom::Start(p) = s {
                self.p = p;
            }
            Ok(self.p)
        }
    }

    #[test]
    fn volne_miesto_fat32_a_body_len_v_nom() {
        let sektorov = 1u64 << 20; // 512 MiB
        let f = crate::oddiel::rozvrh(sektorov, 0).expect("rozvrh");
        let mut d = Riedky::default();
        crate::oddiel::naformatuj(&mut d, 0, &f, 7, b"ORCHIDEA   ").expect("formát");
        let useky = volne_useky_fat(&mut d).expect("voľné");
        // prázdny FAT32: voľné všetko okrem koreňového priečinka (klaster 2)
        assert_eq!(useky.len(), 1, "{useky:?}");
        let (od, do_) = useky[0];
        // obsadiť klaster 1000 v prvej kópii FAT – už nie je voľný (stačí jedna kópia)
        let mut bs = [0u8; 512];
        citaj_na(&mut d, 0, &mut bs).unwrap();
        let g = crate::kontrola_fat::Geometria::zo_sektora(&bs).unwrap();
        zapis_na(&mut d, g.fat_od(0) + 1000 * 4, &0x0FFF_FFFFu32.to_le_bytes()).unwrap();
        let useky = volne_useky_fat(&mut d).expect("voľné");
        assert_eq!(useky.len(), 2, "{useky:?}");
        assert_eq!(useky[0].1, g.klaster_od(1000));
        assert_eq!(useky[1], (g.klaster_od(1001), do_));
        assert_eq!(useky[0].0, od);
        // body: len vo voľnom, od začiatku oddielu; oddiel začína na 64 MiB disku
        let body = body_vo_volnom(&useky, 64 * MIB, sektorov * 512, 4096, 64);
        assert!(!body.is_empty() && body.len() <= 128);
        assert!(body.iter().all(|&b| useky.iter().any(|&(o, k)| o <= b && b + 4096 <= k)), "{body:?}");
        assert!(!body.iter().any(|&b| b < g.klaster_od(1001) && b + 4096 > g.klaster_od(1000)));
        // skúška na oddiele s vrátením obsahu: metadáta FAT ostanú
        let pred = volne_useky_fat(&mut d).unwrap();
        let k = falosna_kapacita_v_bodoch(&mut d, &body, sektorov * 512, 4096, 11, true, &mut |_, _| true)
            .unwrap();
        assert!(k.v_poriadku() && !k.falosna(sektorov * 512), "{k:?}");
        assert_eq!(volne_useky_fat(&mut d).unwrap(), pred);
    }
}

//! **H182 (10. 12. 2026) – obrazy „so S2“ a „bez S2“ s druhým oddielom** (vlastník 9. 12. 20:07: „1. IMG – Domov so
//! S2 + IPTV + S3, 2. IMG – Domov s IPTV + S3 (bez S2)“; 20:37 „napaľovať s párovaním a nastavovaním“; návrh H173
//! časť 7.2).
//!
//! `sadic zostav-obraz` (a tlačidlo „Zostaviť obrazy“ v okne) vyrobí z **aktuálneho obrazu ORCHIDEA OS** (ten istý ZIP
//! alebo `.img`, ktorý Zapisovač zapisuje) súbor `.img` s druhým oddielom FAT32 `ORCHIDEA` do priečinka
//! [`PRIECINOK`] vedľa Zapisovača. Ten leží v priečinku meraní, ale zberač ho **nesynchronizuje** (`sklenik/zberac/src/
//! synchronizacia.rs`, `vynechat`: prvý priečinok cesty bez `_` a bez `(`); na GitHub nejde nikdy.
//!
//! | variant | prvý oddiel | druhý oddiel |
//! |---|---|---|
//! | so S2 | obraz bez `HYBRID.TXT` | `HYBRID/` zo ZIP-u karty s hybridom (obraz Debianu, karta-hybrid.yml – odtiaľ ho berie aj „Pripraviť hybrid“: z 2. oddielu karty zapísanej týmto ZIP-om), **najnovší** `.deb` z `DOPLNKY\` do `HYBRID/doplnky/`, pamäť `_domov` |
//! | bez S2 | obraz bez `HYBRID.TXT` | pamäť `_domov` |
//!
//! **Oba obrazy začínajú Domovom** (vlastník 9. 12. 20:07, rozhodnutie A 10. 12.): `HYBRID.TXT` (R409 – spustenie
//! aplikácie hneď po štarte) v obraze nie je nikdy – ZIP karty s hybridom ho má s iným programom, zmaže sa. S2 je
//! v obraze „so S2“ len **dlaždica na Domove** – KLÍČ ju ukáže, keď je na oddiele FAT 2.–4. (alebo 1.) obraz
//! hybridu a v `HYBRID/doplnky/` aspoň jeden `.deb` (`aplikacia_hybridu::dlazdica_z_nosica`), a po OK spustí
//! hybrid bez `HYBRID.TXT` s `program=doplnok` (`hybrid.rs` `nastavenie_pre_domov`, R421 – program z `.desktop`
//! jediného doplnku; pri viacerých by chýbal riadok `doplnok=`, preto do obrazu ide len najnovší balík).
//!
//! Oba majú na druhom oddiele [`OBSAH`] – zoznam súborov (posun v obraze, dĺžka, CRC-32, cesta). Mená súborov
//! obrazu: `ORCHIDEA 10-12-2026 05-30 so S2.img` (dátum a čas SEČ/SELČ, bez mien aplikácií).
//!
//! **Zápis takého obrazu Zapisovačom** ([`rozpoznaj`]): zapíše sa a bajt po bajte overí len prvý oddiel (po koniec
//! použitej časti – A19) so **zmazaným záznamom druhého oddielu** v MBR; druhý oddiel sa potom vytvorí **cez celú
//! kartu** ako pri ZIP-e s hybridom (R278) a súbory zo zoznamu sa doň skopírujú zo súboru obrazu, každý skontrolovaný
//! čítaním (CRC-32). Iný program (Rufus, Etcher) zapíše obraz bit po bite – karta má len malý druhý oddiel (obsah +
//! 64 MiB): obraz „bez S2“ funguje, **S2 nie** (hybrid potrebuje na dátový obraz ≥ 320 MiB voľných, `klic/src/hybrid.rs`
//! – dlaždica by sa ukázala, ale hybrid by sa nespustil). Obraz „so S2“ zapisujte len Zapisovačom.
//!
//! **Staré obrazy sa nemažú** (v priečinku meraní sa nič nemaže) – okno a výstup príkazu povedia, koľko miesta
//! zaberajú ([`stare_obrazy`]); zmaže ich vlastník sám.
//!
//! **Tokeny, heslá ani adresy v obraze nikdy nie sú** – nastavenia z PC idú na kartu až pri zápise
//! ([`crate::nastavenia_pc`]). Do výstupu a okna len počty a veľkosti – mená balíkov a aplikácií nie.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sklenik_korene::oddiel;

/// Priečinok obrazov vedľa Zapisovača (v priečinku meraní; nesynchronizuje sa).
pub const PRIECINOK: &str = "OBRAZY";
/// Zoznam súborov druhého oddielu obrazu (meno 8.3 – prečíta ho aj `sklenik_karta::citaj_subor_na`).
pub const OBSAH: &str = "ORCHIDEA/OBRAZ.TXT";
/// Prvý riadok zoznamu.
const ZNACKA: &str = "# ORCHIDEA – obsah 2. oddielu obrazu (Zapisovač, zostav-obraz)";
/// Obraz hybridu v ZIP-e karty s hybridom aj na druhom oddiele (R278).
pub const OBRAZ_HYBRIDU: &str = "HYBRID/debian13-arm64.sqfs";
/// Rezerva voľného miesta na druhom oddiele obrazu (návrh H173 7.2: obsah + 64 MiB).
const REZERVA: u64 = 64 << 20;
/// Zarovnanie oddielov: 4 MiB (8192 sektorov) – ako `korene::oddiel`.
const ZAROVNANIE: u64 = 8192;
/// Najmenší oddiel FAT32 s klastrom 4 KiB (`korene::oddiel::rozvrh` – 65 525 klastrov), zarovnaný na 4 MiB.
const NAJMENEJ_SEKTOROV: u64 = 540_672;

/// Variant obrazu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    SoS2,
    BezS2,
}

impl Variant {
    /// Časť mena súboru a textu: „so S2“ / „bez S2“.
    pub fn text(self) -> &'static str {
        match self {
            Variant::SoS2 => "so S2",
            Variant::BezS2 => "bez S2",
        }
    }
}

/// Súbor druhého oddielu v obraze (riadok zoznamu [`OBSAH`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolozkaObrazu {
    pub cesta: String,
    /// posun údajov v súbore obrazu (bajty; súvislé – KORENE `zapis_subory`)
    pub posun: u64,
    pub dlzka: u64,
    pub crc: u32,
}

/// Odkiaľ sa súbor pri zostavení číta.
enum Zdroj {
    Zip(crate::zip::Polozka),
    Subor(PathBuf),
    Pamat(Vec<u8>),
}

/// Čo zostaviť. `obraz` = aktuálny obraz (ZIP z CI alebo `.img`); `hybrid` = ZIP karty s hybridom (pri „so S2“;
/// `None` = `obraz`, ak je to ZIP s `HYBRID/`).
#[derive(Debug)]
pub struct Ziadost<'a> {
    pub obraz: &'a Path,
    pub hybrid: Option<&'a Path>,
    pub variant: Variant,
    pub doplnky: &'a Path,
    pub domov: Option<&'a crate::domov_karta::DomovZPc>,
    pub ciel: &'a Path,
    pub unix_s: i64,
}

/// Výsledok – len počty a veľkosti (bez mien balíkov).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zostavene {
    pub cesta: PathBuf,
    pub variant: Variant,
    pub velkost: u64,
    /// súbory na druhom oddiele (bez zoznamu)
    pub suborov: usize,
    pub bajtov: u64,
    /// súkromné doplnky v obraze (len najnovší – 0 alebo 1) a koľko ich bolo v `DOPLNKY\`
    pub balikov: usize,
    pub balikov_v_doplnkoch: usize,
    pub domov: bool,
    pub odtlacok: String,
    /// ZIP karty s hybridom, z ktorého je obraz Debianu (meno a dátum súboru; pri „bez S2“ nič)
    pub zip_hybridu: Option<String>,
}

impl Zostavene {
    /// Riadok do výstupu a okna (bez mien).
    pub fn popis(&self) -> String {
        format!(
            "obraz {}: {} ({} MB) – 2. oddiel: {} {} ({} MB){}{} · odtlačok BLAKE3 {}",
            self.variant.text(),
            self.cesta.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default(),
            self.velkost.div_ceil(1 << 20),
            self.suborov,
            if self.suborov == 1 { "súbor" } else { "súbory" },
            self.bajtov.div_ceil(1 << 20),
            match (self.balikov, self.balikov_v_doplnkoch) {
                (0, _) => String::new(),
                (_, n) if n > 1 => format!(", súkromný doplnok: najnovší z {n} (dlaždica S2 na Domove)"),
                _ => ", súkromný doplnok 1 (dlaždica S2 na Domove)".into(),
            },
            if self.domov { ", meno a ikona S2/S3 z priečinka meraní" } else { "" },
            &self.odtlacok[..self.odtlacok.len().min(16)]
        ) + &self.zip_hybridu.as_ref().map(|z| format!(" · Debian zo ZIP-u {z}")).unwrap_or_default()
    }
}

/// Meno a dátum ZIP-u (napr. „sklenik-rpi-hybrid.zip z 9. 12. 2026 18:50“) – nech je vidno, z ktorého dňa je Debian.
fn popis_zipu(p: &Path) -> String {
    let meno = p.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
    match std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
    {
        Some(d) => {
            let (r, m, den, h, mi) = sklenik_korene::cas::miestny(d.as_secs() as i64);
            format!("{meno} z {den}. {m}. {r} {h}:{mi:02}")
        }
        None => meno,
    }
}

/// Meno súboru obrazu: `ORCHIDEA 10-12-2026 05-30 so S2.img` (miestny čas SEČ/SELČ).
pub fn meno_suboru(unix_s: i64, v: Variant) -> String {
    let (r, m, d, h, mi) = sklenik_korene::cas::miestny(unix_s);
    format!("ORCHIDEA {d:02}-{m:02}-{r} {h:02}-{mi:02} {}.img", v.text())
}

/// Riadok zoznamu s pevnou dĺžkou (posun a dĺžka 16 číslic hex, CRC 8) – zoznam sa zapíše najprv s nulami a po
/// zápise súborov sa prepíše na mieste tou istou dĺžkou.
fn riadok(p: &PolozkaObrazu) -> String {
    format!("subor={:016x};{:016x};{:08x};{}\r\n", p.posun, p.dlzka, p.crc, p.cesta)
}

fn text_obsahu(v: Variant, p: &[PolozkaObrazu]) -> String {
    let mut t = format!("{ZNACKA}\r\nverzia=1\r\nvariant={}\r\n", v.text());
    for x in p {
        t += &riadok(x);
    }
    t
}

/// Rozbor zoznamu [`OBSAH`] (chyba = poškodený zoznam).
pub fn rozober_obsah(t: &str) -> Result<Vec<PolozkaObrazu>, String> {
    let mut r = t.lines();
    if r.next().map(str::trim) != Some(ZNACKA) {
        return Err("zoznam obrazu nemá značku".into());
    }
    let mut v = Vec::new();
    for l in r.map(str::trim).filter(|l| l.starts_with("subor=")) {
        let mut c = l["subor=".len()..].splitn(4, ';');
        let mut hex = || u64::from_str_radix(c.next().unwrap_or(""), 16).ok();
        let (Some(posun), Some(dlzka), Some(crc)) = (hex(), hex(), hex()) else {
            return Err("poškodený riadok zoznamu obrazu".into());
        };
        let cesta = c.next().unwrap_or("").to_string();
        if cesta.is_empty() || cesta.split('/').any(|k| k.is_empty() || k == "." || k == "..") {
            return Err("nebezpečná cesta v zozname obrazu".into());
        }
        v.push(PolozkaObrazu { cesta, posun, dlzka, crc: crc as u32 });
    }
    Ok(v)
}

/// Obraz ORCHIDEA s druhým oddielom zo [`zostav`] – ako ho zapísať na kartu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObrazSDruhym {
    /// koľko bajtov zo začiatku súboru zapísať (prvý oddiel po koniec použitej časti, zarovnané na 4 MiB)
    pub dlzka_prveho: u64,
    /// záplata sektora 0: záznam druhého oddielu zmazaný (Zapisovač ho vytvorí cez celú kartu)
    pub zaplata_mbr: sklenik_karta::Zaplata,
    /// súbory na skopírovanie na nový druhý oddiel (bez zoznamu)
    pub subory: Vec<PolozkaObrazu>,
    /// koniec prvého oddielu (bajty) – za ním musí byť na karte miesto na 2. oddiel ([`over_miesto_karty`])
    pub koniec_prveho: u64,
    /// obraz „so S2“ (`variant=` v zozname)
    pub so_s2: bool,
}

/// Koniec prvého oddielu obrazu podľa MBR (bajty), `None` = nie je MBR.
pub fn koniec_prveho<R: Read + Seek>(f: &mut R) -> Option<u64> {
    let z = oddiel::zaznamy(&oddiel::citaj_sektor(f, 0).ok()?)?;
    Some((u64::from(z[0].zaciatok) + u64::from(z[0].dlzka)) * oddiel::SEKTOR)
}

/// **H182 (H188 D3a):** unesie karta s `velkost` bajtmi za prvým oddielom (koniec `koniec_prveho`) druhý oddiel? Zapisovač
/// ho vytvára cez zvyšok karty, najmenej 2 GiB (`korene::oddiel::NAJMENEJ_SEKTOROV`). Chyba = nič nezapisovať.
pub fn over_miesto_karty(koniec_prveho: u64, velkost: u64) -> Result<(), String> {
    let zarovnanie = ZAROVNANIE * oddiel::SEKTOR;
    let treba = koniec_prveho.div_ceil(zarovnanie) * zarovnanie + oddiel::NAJMENEJ_SEKTOROV * oddiel::SEKTOR;
    if velkost < treba {
        return Err(format!(
            "na karte nie je miesto na 2. oddiel so S2 a pamäťou Domova: karta má {} MB, treba aspoň {} MB – \
             použite väčšiu kartu (nič sa nezapísalo)",
            velkost / 1_000_000,
            treba.div_ceil(1_000_000)
        ));
    }
    Ok(())
}

/// Staré obrazy v priečinku `ciel` (počet a bajty súborov `.img`) – Zapisovač ich nemaže, len o nich povie.
pub fn stare_obrazy(ciel: &Path) -> (usize, u64) {
    std::fs::read_dir(ciel)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("img")))
        .filter_map(|e| e.metadata().ok().filter(std::fs::Metadata::is_file).map(|m| m.len()))
        .fold((0, 0), |(n, b), d| (n + 1, b + d))
}

/// Riadok o starých obrazoch (prázdny, keď nie sú) – pre výstup príkazu.
pub fn riadok_starych(ciel: &Path) -> String {
    match stare_obrazy(ciel) {
        (0, _) => String::new(),
        (n, b) => format!(
            "V priečinku {PRIECINOK} je {n} starších obrazov ({:.1} GB) – Zapisovač ich nemaže; ak ich nepotrebujete, \
             zmažte ich sami.",
            b as f64 / 1e9
        ),
    }
}

/// **Je to obraz so zoznamom [`OBSAH`] na druhom oddiele?** `None` = nie (obyčajný obraz – zapíše sa celý ako
/// doteraz), `Some(Err)` = vyzerá tak, ale je poškodený (nezapisovať).
pub fn rozpoznaj<R: Read + Seek>(f: &mut R) -> Option<Result<ObrazSDruhym, String>> {
    let mbr = oddiel::citaj_sektor(f, 0).ok()?;
    let z = oddiel::zaznamy(&mbr)?;
    if !matches!(z[1].typ, 0x0B | 0x0C) || z[1].dlzka == 0 {
        return None;
    }
    let zaklad = u64::from(z[1].zaciatok) * oddiel::SEKTOR;
    // obraz zo [`zostav`] končí presne druhým oddielom – záloha celej karty (`sadic zaloha`, aj karty zapísanej
    // iným programom z takého obrazu) je dlhšia a obnoví sa celá, bit po bite
    let koniec = (u64::from(z[1].zaciatok) + u64::from(z[1].dlzka)) * oddiel::SEKTOR;
    if f.seek(SeekFrom::End(0)).ok()? != koniec {
        return None;
    }
    let bs = oddiel::citaj_sektor(f, zaklad / oddiel::SEKTOR).ok()?;
    if &bs[71..82] != oddiel::MENOVKA_KARTY {
        return None;
    }
    let t = sklenik_karta::citaj_subor_na(f, zaklad, OBSAH).ok()?;
    Some(over_obsah(f, &z, &String::from_utf8_lossy(&t)))
}

fn over_obsah<R: Read + Seek>(f: &mut R, z: &[oddiel::Zaznam; 4], t: &str) -> Result<ObrazSDruhym, String> {
    let dlzka_suboru = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    let (od, po) = (
        u64::from(z[1].zaciatok) * oddiel::SEKTOR,
        (u64::from(z[1].zaciatok) + u64::from(z[1].dlzka)) * oddiel::SEKTOR,
    );
    let subory: Vec<PolozkaObrazu> =
        rozober_obsah(t)?.into_iter().filter(|p| !p.cesta.eq_ignore_ascii_case(OBSAH)).collect();
    for p in &subory {
        if p.dlzka > 0 && (p.posun < od || p.posun + p.dlzka > po.min(dlzka_suboru)) {
            return Err(format!("zoznam obrazu: súbor mimo druhého oddielu ({} B)", p.dlzka));
        }
    }
    let r = sklenik_karta::rozmery(f)?;
    let dlzka_prveho =
        r.koniec_udajov.div_ceil(sklenik_karta::ZAROVNANIE_OBRAZU) * sklenik_karta::ZAROVNANIE_OBRAZU;
    let dlzka_prveho = dlzka_prveho.min(od).min(dlzka_suboru);
    if dlzka_prveho < r.koniec_udajov {
        return Err("obraz je neúplný (prvý oddiel)".into());
    }
    Ok(ObrazSDruhym {
        dlzka_prveho,
        zaplata_mbr: sklenik_karta::Zaplata { posun: 462, data: vec![0u8; 16] },
        subory,
        koniec_prveho: (u64::from(z[0].zaciatok) + u64::from(z[0].dlzka)) * oddiel::SEKTOR,
        so_s2: t.lines().any(|r| r.trim() == format!("variant={}", Variant::SoS2.text())),
    })
}

/// ZIP karty s hybridom (`HYBRID/debian13-arm64.sqfs` medzi položkami)?
pub fn je_zip_s_hybridom(p: &Path) -> bool {
    polozky_hybridu(p).is_ok_and(|v| v.iter().any(|x| x.meno == OBRAZ_HYBRIDU))
}

/// Položky `HYBRID/` zo ZIP-u (prázdne, keď to nie je ZIP).
fn polozky_hybridu(p: &Path) -> Result<Vec<crate::zip::Polozka>, String> {
    let mut f = File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut znacka = [0u8; 4];
    if f.read(&mut znacka).map_err(|e| e.to_string())? != 4 || znacka != *b"PK\x03\x04" {
        return Ok(Vec::new());
    }
    Ok(crate::zip::polozky(&mut f)
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|x| x.meno.starts_with("HYBRID/") && !x.meno.ends_with('/'))
        .collect())
}

/// Najnovší ZIP karty s hybridom medzi `miesta` (mená `sklenik*.zip` – ako hľadanie obrazu v okne).
pub fn najdi_zip_s_hybridom(miesta: &[PathBuf]) -> Option<PathBuf> {
    let mut najlepsi: Option<(std::time::SystemTime, PathBuf)> = None;
    for m in miesta {
        for z in std::fs::read_dir(m).into_iter().flatten().flatten() {
            let meno = z.file_name().to_string_lossy().to_lowercase();
            if !(meno.starts_with("sklenik") && meno.ends_with(".zip")) || !je_zip_s_hybridom(&z.path()) {
                continue;
            }
            let cas = z.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            if najlepsi.as_ref().is_none_or(|(c, _)| cas > *c) {
                najlepsi = Some((cas, z.path()));
            }
        }
    }
    najlepsi.map(|(_, p)| p)
}

/// Balíky `.deb` z priečinka doplnkov (od najstaršieho) – ako „Pripraviť hybrid“.
fn baliky(doplnky: &Path) -> Vec<(PathBuf, u64)> {
    let mut v: Vec<(std::time::SystemTime, PathBuf, u64)> = std::fs::read_dir(doplnky)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("deb")))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), e.path(), m.len()))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, p, n)| (p, n)).collect()
}

/// Dočasný obraz rozbalený zo ZIP sa po práci zmaže; rozpísaný výstup tiež.
struct Upratanie(Option<PathBuf>);

impl Drop for Upratanie {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Zápis s CRC-32 a priebehom.
struct SCrc<'a> {
    w: &'a mut dyn Write,
    crc: crate::zip::Crc32,
    hotovo: &'a mut u64,
    spolu: u64,
    priebeh: &'a mut dyn FnMut(u64, u64),
    zrus: &'a AtomicBool,
}

impl Write for SCrc<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.zrus.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("zrušené"));
        }
        let n = self.w.write(b)?;
        self.crc.pridaj(&b[..n]);
        *self.hotovo += n as u64;
        (self.priebeh)(*self.hotovo, self.spolu);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.w.flush()
    }
}

/// Prekopíruje `n` bajtov z `r` do `w` po kusoch 4 MiB.
fn kopiruj(r: &mut dyn Read, w: &mut dyn Write, n: u64) -> std::io::Result<()> {
    let mut kus = vec![0u8; 4 << 20];
    let mut zostava = n;
    while zostava > 0 {
        let m = zostava.min(kus.len() as u64) as usize;
        r.read_exact(&mut kus[..m])?;
        w.write_all(&kus[..m])?;
        zostava -= m as u64;
    }
    Ok(())
}

/// CRC-32 `n` bajtov súboru od `posun`.
fn crc_v_subore(f: &mut File, posun: u64, n: u64) -> std::io::Result<u32> {
    let mut c = crate::zip::Crc32::novy();
    let mut kus = vec![0u8; 4 << 20];
    f.seek(SeekFrom::Start(posun))?;
    let mut zostava = n;
    while zostava > 0 {
        let m = zostava.min(kus.len() as u64) as usize;
        f.read_exact(&mut kus[..m])?;
        c.pridaj(&kus[..m]);
        zostava -= m as u64;
    }
    Ok(c.hodnota())
}

/// **Zostaví obraz** podľa `z` do priečinka `z.ciel` (rozpísaný ako `….img.cast`, po kontrole premenovaný). Priebeh
/// (hotové, spolu) v bajtoch kopírovania; `zrus` preruší prácu (rozpísaný súbor sa zmaže).
pub fn zostav(
    z: &Ziadost,
    priebeh: &mut dyn FnMut(u64, u64),
    zrus: &AtomicBool,
) -> Result<Zostavene, String> {
    // 1. obraz (aj zo ZIP-u) – len ORCHIDEA OS s jediným oddielom
    let (cesta_obrazu, docasny) =
        crate::zip::priprav_obraz(z.obraz).map_err(|e| format!("{}: {e}", z.obraz.display()))?;
    let _upratanie_obrazu = Upratanie(docasny.then(|| cesta_obrazu.clone()));
    // H508: nový obraz bude iný (bez podpisu), preto sa overí pôvodný; neplatný podpis = nič sa nezostaví
    crate::podpis_obrazu::over_subor(z.obraz, &cesta_obrazu, &mut |_, _| {})?;
    let mut zdroj = File::open(&cesta_obrazu).map_err(|e| e.to_string())?;
    sklenik_karta::citaj_nastavenie(&mut zdroj).map_err(|e| format!("nie je to obraz ORCHIDEA OS: {e}"))?;
    let mbr = oddiel::citaj_sektor(&mut zdroj, 0).map_err(|e| e.to_string())?;
    let zz = oddiel::zaznamy(&mbr).ok_or("obraz nemá tabuľku oddielov MBR")?;
    if zz[1..].iter().any(|x| x.dlzka != 0 || x.typ != 0) {
        return Err(
            "obraz už má druhý oddiel – zostavte z obrazu z GitHubu (ZIP alebo sklenik-rpi.img)".into()
        );
    }
    let dlzka_zdroja = zdroj.metadata().map_err(|e| e.to_string())?.len();
    let r = sklenik_karta::rozmery(&mut zdroj)?;
    r.over_subor(dlzka_zdroja)?;
    let koniec_prveho = (u64::from(zz[0].zaciatok) + u64::from(zz[0].dlzka)) * oddiel::SEKTOR;
    // 2. súbory druhého oddielu
    let mut subory: Vec<(String, u64, Zdroj)> = Vec::new();
    let (mut balikov, mut balikov_v_doplnkoch) = (0, 0);
    let zip_hybridu = z.hybrid.unwrap_or(z.obraz);
    if z.variant == Variant::SoS2 {
        let h = polozky_hybridu(zip_hybridu)?;
        if !h.iter().any(|x| x.meno == OBRAZ_HYBRIDU) {
            return Err(
                "Na obraz so S2 treba ZIP karty s hybridom (sklenik-rpi-hybrid z GitHub Actions – karta s \
                        hybridom). Stiahnite ho vedľa Zapisovača alebo do Stiahnutých súborov."
                    .into(),
            );
        }
        for p in h {
            subory.push((p.meno.clone(), p.velkost, Zdroj::Zip(p)));
        }
        let b = baliky(z.doplnky);
        if b.is_empty() {
            return Err(format!(
                "V priečinku doplnkov nie je žiadny balík .deb – skopírujte doň raz inštalačný balík súkromnej \
                 aplikácie pre arm64 (súbor .deb):\n{}",
                z.doplnky.display()
            ));
        }
        // len najnovší balík: dlaždica S2 bez HYBRID.TXT spustí jedinú aplikáciu doplnkov (R421)
        balikov_v_doplnkoch = b.len();
        if let Some((p, n)) = b.into_iter().last() {
            let meno = p.file_name().map(|m| m.to_string_lossy().to_string()).unwrap_or_default();
            subory.push((format!("HYBRID/doplnky/{meno}"), n, Zdroj::Subor(p)));
            balikov = 1;
        }
    }
    let domov = match z.domov {
        Some(d) => d.subory_na_novy_oddiel().map_err(|e| format!("pamäť _domov: {:?}", e.kind()))?,
        None => Vec::new(),
    };
    let ma_domov = !domov.is_empty();
    for (c, d) in domov {
        subory.push((c, d.len() as u64, Zdroj::Pamat(d)));
    }
    // zoznam s nulami (pevná dĺžka) – prepíše sa po zápise
    let mut polozky: Vec<PolozkaObrazu> = subory
        .iter()
        .map(|(c, n, _)| PolozkaObrazu { cesta: c.clone(), posun: 0, dlzka: *n, crc: 0 })
        .collect();
    let dlzka_obsahu = text_obsahu(z.variant, &polozky).len() as u64;
    // 3. výstup
    std::fs::create_dir_all(z.ciel).map_err(|e| format!("{}: {e}", z.ciel.display()))?;
    let mut meno = meno_suboru(z.unix_s, z.variant);
    for n in 2..100 {
        if !z.ciel.join(&meno).exists() {
            break;
        }
        meno = meno_suboru(z.unix_s, z.variant).replace(".img", &format!(" {n}.img"));
    }
    let hotovy = z.ciel.join(&meno);
    let rozpisany = z.ciel.join(format!("{meno}.cast"));
    let mut upratanie = Upratanie(Some(rozpisany.clone()));
    let mut out = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&rozpisany)
        .map_err(|e| format!("{}: {e}", rozpisany.display()))?;
    let spolu = dlzka_zdroja.min(koniec_prveho) + subory.iter().map(|(_, n, _)| n).sum::<u64>();
    let mut hotovo = 0u64;
    {
        zdroj.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut w = SCrc {
            w: &mut out,
            crc: crate::zip::Crc32::novy(),
            hotovo: &mut hotovo,
            spolu,
            priebeh: &mut *priebeh,
            zrus,
        };
        kopiruj(&mut zdroj, &mut w, dlzka_zdroja.min(koniec_prveho))
            .map_err(|e| format!("kopírovanie obrazu: {e}"))?;
    }
    // prvý oddiel: bez HYBRID.TXT – oba obrazy začínajú Domovom (ZIP karty s hybridom ho má, zmaže sa)
    let zaklad1 = u64::from(zz[0].zaciatok) * oddiel::SEKTOR;
    oddiel::zapis_do_korena(&mut out, zaklad1, "HYBRID.TXT", None, z.unix_s)
        .map_err(|e| format!("HYBRID.TXT: {e}"))?;
    // 4. druhý oddiel: obsah + 64 MiB, zarovnané na 4 MiB, aspoň najmenší FAT32
    let zaciatok = (koniec_prveho / oddiel::SEKTOR).div_ceil(ZAROVNANIE) * ZAROVNANIE;
    let obsah_b: u64 = subory.iter().map(|(_, n, _)| n.div_ceil(32 << 10) * (32 << 10)).sum::<u64>()
        + dlzka_obsahu
        + (1 << 20);
    let sektorov = ((obsah_b + REZERVA) / oddiel::SEKTOR).div_ceil(ZAROVNANIE) * ZAROVNANIE;
    let sektorov = sektorov.max(NAJMENEJ_SEKTOROV);
    let z2 = oddiel::Zaznam {
        typ: 0x0C,
        zaciatok: u32::try_from(zaciatok).map_err(|_| "obraz je priveľký")?,
        dlzka: u32::try_from(sektorov).map_err(|_| "obraz je priveľký")?,
    };
    let f2 = oddiel::rozvrh(sektorov, z2.zaciatok)?;
    let cislo = (z.unix_s as u32) ^ 0x1820_0000;
    oddiel::naformatuj(&mut out, zaciatok * oddiel::SEKTOR, &f2, cislo, oddiel::MENOVKA_KARTY)
        .map_err(|e| format!("druhý oddiel: {e}"))?;
    let mut na_oddiel: Vec<oddiel::SuborNaOddiel> = subory
        .iter()
        .map(|(c, n, _)| oddiel::SuborNaOddiel { cesta: c.clone(), dlzka: *n, cas: None })
        .collect();
    na_oddiel.push(oddiel::SuborNaOddiel { cesta: OBSAH.into(), dlzka: dlzka_obsahu, cas: None });
    let mut zip_f = if subory.iter().any(|(_, _, s)| matches!(s, Zdroj::Zip(_))) {
        Some(File::open(zip_hybridu).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let mut crc = vec![0u32; subory.len()];
    let nuly = text_obsahu(z.variant, &polozky);
    let posuny = oddiel::zapis_subory(&mut out, &z2, z.unix_s, &na_oddiel, &mut |i, w| {
        let Some((_, n, s)) = subory.get(i) else { return w.write_all(nuly.as_bytes()) };
        let mut sc = SCrc {
            w,
            crc: crate::zip::Crc32::novy(),
            hotovo: &mut hotovo,
            spolu,
            priebeh: &mut *priebeh,
            zrus,
        };
        match (s, zip_f.as_mut()) {
            (Zdroj::Zip(p), Some(f)) => {
                crate::zip::rozbal(f, p, &mut sc)?;
            }
            (Zdroj::Subor(p), _) => kopiruj(&mut File::open(p)?, &mut sc, *n)?,
            (Zdroj::Pamat(d), _) => sc.write_all(d)?,
            (Zdroj::Zip(_), None) => return Err(std::io::Error::other("ZIP sa nedá otvoriť")),
        }
        crc[i] = sc.crc.hodnota();
        Ok(())
    })
    .map_err(|e| {
        if zrus.load(Ordering::Relaxed) {
            return "zrušené".to_string();
        }
        // mená súkromných balíkov do správy nejdú (H188 D2)
        crate::zip::bez_mien_balikov(&format!("druhý oddiel: {e}"), subory.iter().map(|(c, _, _)| c.as_str()))
    })?;
    for (i, p) in polozky.iter_mut().enumerate() {
        p.posun = posuny[i];
        p.crc = crc[i];
    }
    // zoznam na mieste (tá istá dĺžka), oddiel po koniec, záznam v MBR
    let text = text_obsahu(z.variant, &polozky);
    if text.len() as u64 != dlzka_obsahu {
        return Err("zoznam obrazu zmenil dĺžku".into());
    }
    let mut b = text.into_bytes();
    b.resize(b.len().div_ceil(512) * 512, 0);
    let kde = posuny[subory.len()];
    let koniec = (u64::from(z2.zaciatok) + u64::from(z2.dlzka)) * oddiel::SEKTOR;
    let novy_mbr = oddiel::s_oddielom(&mbr, z2);
    out.seek(SeekFrom::Start(kde))
        .and_then(|_| out.write_all(&b))
        .and_then(|()| out.set_len(koniec))
        .and_then(|()| out.seek(SeekFrom::Start(0)))
        .and_then(|_| out.write_all(&novy_mbr))
        .and_then(|()| out.sync_all())
        .map_err(|e| format!("{}: {e}", rozpisany.display()))?;
    // 5. kontrola čítaním: zoznam cez FAT druhého oddielu, každý súbor (CRC-32), prvý oddiel (SKLENIK.TXT, HYBRID.TXT)
    let o = rozpoznaj(&mut out).ok_or("kontrola: obraz nemá zoznam druhého oddielu")??;
    if o.subory != polozky {
        return Err("kontrola: zoznam druhého oddielu nesedí".into());
    }
    for p in &polozky {
        if crc_v_subore(&mut out, p.posun, p.dlzka).map_err(|e| e.to_string())? != p.crc {
            return Err(format!("kontrola: súbor na druhom oddiele sa nezhoduje ({} B)", p.dlzka));
        }
    }
    sklenik_karta::citaj_nastavenie(&mut out).map_err(|e| format!("kontrola: {e}"))?;
    if sklenik_karta::citaj_subor(&mut out, "HYBRID.TXT").is_ok() {
        return Err("kontrola: na prvom oddiele ostal HYBRID.TXT".into());
    }
    // odtlačok BLAKE3 celého obrazu (ako pri zápise karty)
    let mut hs = orchidea_jadro::Hasovac::novy();
    out.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut kus = vec![0u8; 4 << 20];
    loop {
        if zrus.load(Ordering::Relaxed) {
            return Err("zrušené".into());
        }
        let n = out.read(&mut kus).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hs.pridaj(&kus[..n]);
    }
    drop(out);
    std::fs::rename(&rozpisany, &hotovy).map_err(|e| format!("{}: {e}", hotovy.display()))?;
    upratanie.0 = None;
    Ok(Zostavene {
        cesta: hotovy,
        variant: z.variant,
        velkost: koniec,
        suborov: polozky.len(),
        bajtov: polozky.iter().map(|p| p.dlzka).sum(),
        balikov,
        balikov_v_doplnkoch,
        domov: ma_domov,
        odtlacok: hs.dokonci().to_string(),
        zip_hybridu: (z.variant == Variant::SoS2).then(|| popis_zipu(zip_hybridu)),
    })
}

/// **H384 – nový súbor na 2. oddiel obrazu** ([`dopln_druhy`]): cesta na oddiele (s `/`), dĺžka a odkiaľ sa číta.
pub enum NovySubor {
    /// súbor na PC (číta sa až pri zápise; CRC-32 z prečítaných bajtov)
    Subor(PathBuf),
    /// obsah v pamäti
    Pamat(Vec<u8>),
}

/// Najviac bajtov súborov, ktoré už 2. oddiel obrazu má a [`dopln_druhy`] ich prenesie (číta ich do pamäte).
pub const NAJVIAC_PRENESENYCH_B: u64 = 256 << 20;

/// **H384 – doplnenie súborov na 2. oddiel obrazu** (obraz u používateľa – súkromné údaje z PC): 2. oddiel so
/// zoznamom [`OBSAH`] sa zostaví znova od konca 1. oddielu (zarovnaný ako v [`zostav`]) – súbory, ktoré už mal (každý
/// overený CRC-32, najviac [`NAJVIAC_PRENESENYCH_B`]), a `nove`; obraz bez 2. oddielu ho dostane. Na oddiele ostane
/// voľných aspoň `volne_b` + [`REZERVA`]. Súbory pod priečinkami `nahrad` (napr. šetriče a pozadia H484 z predošlej
/// prípravy) sa neprenesú. Obraz „so S2“ a cudzí 2. oddiel → chyba, obraz sa nezmení. Potom kontrola čítaním ([`rozpoznaj`],
/// CRC-32 každého súboru). Vráti (súborov spolu, bajtov nových). Do správ len počty.
pub fn dopln_druhy(
    f: &mut File,
    nove: Vec<(String, u64, NovySubor)>,
    nahrad: &[&str],
    volne_b: u64,
    unix_s: i64,
) -> Result<(usize, u64), String> {
    let mbr = oddiel::citaj_sektor(f, 0).map_err(|e| format!("obraz sa nedá prečítať ({:?})", e.kind()))?;
    let zz = oddiel::zaznamy(&mbr).ok_or("obraz nemá tabuľku oddielov MBR")?;
    if zz[2..].iter().any(|x| x.dlzka != 0 || x.typ != 0) {
        return Err("obraz má viac ako dva oddiely".into());
    }
    // 1. súbory, ktoré 2. oddiel už má – do pamäte (oddiel sa prepíše)
    let mut subory: Vec<(String, u64, Zdroj)> = Vec::new();
    match rozpoznaj(f) {
        Some(Ok(o)) if o.so_s2 => return Err("obraz „so S2“ – na obraz u používateľa nie".into()),
        Some(Ok(o)) => {
            if o.subory.iter().map(|p| p.dlzka).sum::<u64>() > NAJVIAC_PRENESENYCH_B {
                return Err("2. oddiel obrazu má priveľa súborov na prenesenie".into());
            }
            let pod = |c: &str| {
                nahrad.iter().any(|n| {
                    c.len() > n.len()
                        && c.as_bytes()[..n.len()].eq_ignore_ascii_case(n.as_bytes())
                        && c.as_bytes()[n.len()] == b'/'
                })
            };
            for p in o.subory.iter().filter(|p| !pod(&p.cesta)) {
                let mut d = vec![0u8; p.dlzka as usize];
                f.seek(SeekFrom::Start(p.posun))
                    .and_then(|_| f.read_exact(&mut d))
                    .map_err(|e| format!("2. oddiel obrazu ({:?})", e.kind()))?;
                let mut c = crate::zip::Crc32::novy();
                c.pridaj(&d);
                if c.hodnota() != p.crc {
                    return Err("2. oddiel obrazu je poškodený (CRC-32 súboru nesedí)".into());
                }
                subory.push((p.cesta.clone(), p.dlzka, Zdroj::Pamat(d)));
            }
        }
        Some(Err(e)) => return Err(e),
        None if zz[1].dlzka != 0 || zz[1].typ != 0 => {
            return Err("obraz má 2. oddiel bez zoznamu Zapisovača".into());
        }
        None => {}
    }
    let nove_b: u64 = nove.iter().map(|(_, n, _)| n).sum();
    for (c, n, s) in nove {
        if subory.iter().any(|(x, _, _)| x.eq_ignore_ascii_case(&c)) {
            return Err("súbor je na 2. oddiele dvakrát".into());
        }
        subory.push((
            c,
            n,
            match s {
                NovySubor::Subor(p) => Zdroj::Subor(p),
                NovySubor::Pamat(d) => Zdroj::Pamat(d),
            },
        ));
    }
    let mut polozky: Vec<PolozkaObrazu> = subory
        .iter()
        .map(|(c, n, _)| PolozkaObrazu { cesta: c.clone(), posun: 0, dlzka: *n, crc: 0 })
        .collect();
    let dlzka_obsahu = text_obsahu(Variant::BezS2, &polozky).len() as u64;
    // 2. rozmer a miesto ako v [`zostav`] (+ voľné miesto pre krabičku)
    let koniec_prveho = (u64::from(zz[0].zaciatok) + u64::from(zz[0].dlzka)) * oddiel::SEKTOR;
    let zaciatok = (koniec_prveho / oddiel::SEKTOR).div_ceil(ZAROVNANIE) * ZAROVNANIE;
    let obsah_b: u64 = subory.iter().map(|(_, n, _)| n.div_ceil(32 << 10) * (32 << 10)).sum::<u64>()
        + dlzka_obsahu
        + (1 << 20)
        + (subory.len() as u64) * 256;
    let sektorov = ((obsah_b + volne_b + REZERVA) / oddiel::SEKTOR).div_ceil(ZAROVNANIE) * ZAROVNANIE;
    let sektorov = sektorov.max(NAJMENEJ_SEKTOROV);
    let z2 = oddiel::Zaznam {
        typ: 0x0C,
        zaciatok: u32::try_from(zaciatok).map_err(|_| "obraz je priveľký")?,
        dlzka: u32::try_from(sektorov).map_err(|_| "obraz je priveľký")?,
    };
    let f2 = oddiel::rozvrh(sektorov, z2.zaciatok)?;
    // 3. nový 2. oddiel (starý obsah je v pamäti; za koncom 1. oddielu nič iné nie je)
    f.set_len(zaciatok * oddiel::SEKTOR).map_err(|e| format!("obraz ({:?})", e.kind()))?;
    let cislo = (unix_s as u32) ^ 0x1838_4000;
    oddiel::naformatuj(f, zaciatok * oddiel::SEKTOR, &f2, cislo, oddiel::MENOVKA_KARTY)
        .map_err(|e| format!("druhý oddiel: {e}"))?;
    let mut na_oddiel: Vec<oddiel::SuborNaOddiel> = subory
        .iter()
        .map(|(c, n, _)| oddiel::SuborNaOddiel { cesta: c.clone(), dlzka: *n, cas: None })
        .collect();
    na_oddiel.push(oddiel::SuborNaOddiel { cesta: OBSAH.into(), dlzka: dlzka_obsahu, cas: None });
    let mut crc = vec![0u32; subory.len()];
    let nuly = text_obsahu(Variant::BezS2, &polozky);
    let (mut hotovo, zrus) = (0u64, AtomicBool::new(false));
    let posuny = oddiel::zapis_subory(f, &z2, unix_s, &na_oddiel, &mut |i, w| {
        let Some((_, n, s)) = subory.get(i) else { return w.write_all(nuly.as_bytes()) };
        let mut sc = SCrc {
            w,
            crc: crate::zip::Crc32::novy(),
            hotovo: &mut hotovo,
            spolu: 0,
            priebeh: &mut |_, _| {},
            zrus: &zrus,
        };
        match s {
            Zdroj::Subor(p) => {
                let mut z = File::open(p)?;
                if z.metadata()?.len() != *n {
                    return Err(std::io::Error::other("súbor na PC sa medzitým zmenil"));
                }
                kopiruj(&mut z, &mut sc, *n)?;
            }
            Zdroj::Pamat(d) => sc.write_all(d)?,
            Zdroj::Zip(_) => return Err(std::io::Error::other("ZIP tu nie")),
        }
        crc[i] = sc.crc.hodnota();
        Ok(())
    })
    .map_err(|e| format!("druhý oddiel: {e}"))?;
    for (i, p) in polozky.iter_mut().enumerate() {
        p.posun = posuny[i];
        p.crc = crc[i];
    }
    let text = text_obsahu(Variant::BezS2, &polozky);
    if text.len() as u64 != dlzka_obsahu {
        return Err("zoznam obrazu zmenil dĺžku".into());
    }
    let mut b = text.into_bytes();
    b.resize(b.len().div_ceil(512) * 512, 0);
    let kde = posuny[subory.len()];
    let koniec = (u64::from(z2.zaciatok) + u64::from(z2.dlzka)) * oddiel::SEKTOR;
    let novy_mbr = oddiel::s_oddielom(&mbr, z2);
    f.seek(SeekFrom::Start(kde))
        .and_then(|_| f.write_all(&b))
        .and_then(|()| f.set_len(koniec))
        .and_then(|()| f.seek(SeekFrom::Start(0)))
        .and_then(|_| f.write_all(&novy_mbr))
        .and_then(|()| f.sync_all())
        .map_err(|e| format!("obraz ({:?})", e.kind()))?;
    // 4. kontrola čítaním
    let o = rozpoznaj(f).ok_or("kontrola: obraz nemá zoznam druhého oddielu")??;
    if o.subory != polozky || o.so_s2 {
        return Err("kontrola: zoznam druhého oddielu nesedí".into());
    }
    for p in &polozky {
        if crc_v_subore(f, p.posun, p.dlzka).map_err(|e| e.to_string())? != p.crc {
            return Err(format!("kontrola: súbor na druhom oddiele sa nezhoduje ({} B)", p.dlzka));
        }
    }
    sklenik_karta::citaj_nastavenie(f).map_err(|e| format!("kontrola: {e}"))?;
    Ok((polozky.len(), nove_b))
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;

    #[test]
    fn meno_suboru_s_datumom_a_casom() {
        // 10. 12. 2026 04:30 UTC = 05:30 SEČ
        let t = 1_796_877_000;
        let (r, m, d, h, mi) = sklenik_korene::cas::miestny(t);
        assert_eq!((r, m, d), (2026, 12, 10));
        let s = meno_suboru(t, Variant::SoS2);
        assert_eq!(s, format!("ORCHIDEA 10-12-2026 {h:02}-{mi:02} so S2.img"));
        assert!(meno_suboru(t, Variant::BezS2).ends_with(" bez S2.img"));
    }

    /// ZIP „uložený“ (metóda 0) – len pre skúšky (syntetický ZIP karty s hybridom, APPNOTE 4.3.7 a 4.3.12).
    pub(crate) fn zip_ulozeny(subory: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut z, mut adresar) = (Vec::new(), Vec::new());
        for (meno, data) in subory {
            let mut c = crate::zip::Crc32::novy();
            c.pridaj(data);
            let (crc, n, m, posun) = (c.hodnota(), data.len() as u32, meno.len() as u16, z.len() as u32);
            z.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            z.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            for x in [crc, n, n] {
                z.extend_from_slice(&x.to_le_bytes());
            }
            z.extend_from_slice(&m.to_le_bytes());
            z.extend_from_slice(&[0, 0]);
            z.extend_from_slice(meno.as_bytes());
            z.extend_from_slice(data);
            adresar.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            adresar.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            for x in [crc, n, n] {
                adresar.extend_from_slice(&x.to_le_bytes());
            }
            adresar.extend_from_slice(&m.to_le_bytes());
            adresar.extend_from_slice(&[0; 12]);
            adresar.extend_from_slice(&posun.to_le_bytes());
            adresar.extend_from_slice(meno.as_bytes());
        }
        let (posun, dlzka, pocet) = (z.len() as u32, adresar.len() as u32, subory.len() as u16);
        z.extend_from_slice(&adresar);
        z.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&pocet.to_le_bytes());
        z.extend_from_slice(&pocet.to_le_bytes());
        z.extend_from_slice(&dlzka.to_le_bytes());
        z.extend_from_slice(&posun.to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        z
    }

    /// Oddiel súboru ako samostatný disk (úplná kontrola `oprava_fat::analyzuj`).
    struct Oddiel<'a> {
        f: &'a mut File,
        zaklad: u64,
    }

    impl Read for Oddiel<'_> {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.f.read(b)
        }
    }

    impl Seek for Oddiel<'_> {
        fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
            match p {
                SeekFrom::Start(n) => self.f.seek(SeekFrom::Start(self.zaklad + n)).map(|x| x - self.zaklad),
                _ => Err(std::io::Error::other("len od začiatku")),
            }
        }
    }

    /// „Karta“, ktorá odmietne zápis obsahu balíka S2 (sektor plný bajtov 9 – syntetický .deb v skúške).
    struct Odmietne {
        f: File,
    }

    impl Read for Odmietne {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.f.read(b)
        }
    }

    impl Write for Odmietne {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if b.len() >= 512 && b[..512].iter().all(|&x| x == 9) {
                return Err(std::io::Error::other("I/O chyba karty (skúška)"));
            }
            self.f.write(b)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.f.flush()
        }
    }

    impl Seek for Odmietne {
        fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
            self.f.seek(p)
        }
    }

    /// Oddiel `i` (0 = prvý) bez chýb súborového systému (fatgen103 – úplná kontrola KORENÍ).
    pub(crate) fn bez_chyb(f: &mut File, i: usize) -> u64 {
        let z = oddiel::zaznamy(&oddiel::citaj_sektor(f, 0).unwrap()).unwrap();
        let zaklad = u64::from(z[i].zaciatok) * 512;
        let a = sklenik_korene::oprava_fat::analyzuj(&mut Oddiel { f, zaklad }).unwrap();
        assert!(!a.chyba() && !a.chyby.fsinfo, "oddiel {i}: {a:?}");
        zaklad
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sadic-h182-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Priečinok meraní so syntetickým `_domov` (meno S3 `meno`).
    fn merania(k: &Path, meno: &str) -> PathBuf {
        let m = k.join(format!("ZBER-{meno}"));
        for (a, t) in [("S3", meno), ("S2", "Skúška Doplnok")] {
            let d = m.join("_domov").join(a);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("APLIKACIA.TXT"), format!("meno={t}\r\n")).unwrap();
        }
        m
    }

    /// **H182 – celý postup:** zo syntetického ZIP-u karty s hybridom (obraz A19 s `HYBRID.TXT` iného programu,
    /// syntetický obraz Debianu) a syntetických `.deb` obraz „so S2“ a „bez S2“; potom zápis obrazu na „kartu“
    /// (riedky súbor 4 GiB) ako Zapisovač: prvý oddiel bajt po bajte bez záznamu druhého, druhý oddiel cez celú kartu so
    /// súbormi zo súboru obrazu (CRC-32), pamäť `_domov` z PC má prednosť. Všetky oddiely bez chýb (fatgen103).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h182_obrazy_so_s2_a_bez_s2_a_zapis_na_kartu() {
        // karta 3,25 GiB: za prvým oddielom (1028 MiB) ešte 2,2 GiB – najmenší druhý oddiel karty je 2 GiB
        const KARTA: u64 = 3328 << 20;
        let k = docasny("obrazy");
        let t = 1_796_877_000;
        // obraz A19 (prvý oddiel 1 GiB, skrátený) s HYBRID.TXT ako v ZIP-e karty s hybridom (karta-hybrid.yml)
        let mut img = std::io::Cursor::new(sklenik_karta::skusobny_obraz_skrateny(8192, 2_097_152, 8));
        oddiel::zapis_do_korena(&mut img, 8192 * 512, "HYBRID.TXT", Some(b"program=/usr/bin/skuska\n"), t)
            .unwrap();
        let img = img.into_inner();
        let sqfs: Vec<u8> = (0..300_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        let zip = k.join("sklenik-rpi-hybrid.zip");
        std::fs::write(
            &zip,
            zip_ulozeny(&[
                ("sklenik-rpi.img", &img),
                (OBRAZ_HYBRIDU, &sqfs),
                ("HYBRID/balicky-verzie.txt", b"skuska 1.0\n"),
            ]),
        )
        .unwrap();
        assert!(
            je_zip_s_hybridom(&zip) && najdi_zip_s_hybridom(std::slice::from_ref(&k)) == Some(zip.clone())
        );
        let dop = k.join("DOPLNKY");
        std::fs::create_dir_all(&dop).unwrap();
        let m = merania(&k, "Skúška Kino");
        let domov = crate::domov_karta::DomovZPc::z_adresara(&m).unwrap();
        let ciel = k.join(PRIECINOK);
        let ziadost = |v| Ziadost {
            obraz: &zip,
            hybrid: None,
            variant: v,
            doplnky: &dop,
            domov: Some(&domov),
            ciel: &ciel,
            unix_s: t,
        };
        let zrus = AtomicBool::new(false);
        // bez balíka .deb so S2 nie (návod); obyčajný obraz bez ZIP-u s hybridom tiež nie
        let e = zostav(&ziadost(Variant::SoS2), &mut |_, _| {}, &zrus).unwrap_err();
        assert!(e.contains("balík .deb"), "{e}");
        let iba_img = k.join("sklenik-rpi.img");
        std::fs::write(&iba_img, &img).unwrap();
        let e = zostav(&Ziadost { obraz: &iba_img, ..ziadost(Variant::SoS2) }, &mut |_, _| {}, &zrus)
            .unwrap_err();
        assert!(e.contains("ZIP karty s hybridom"), "{e}");
        std::fs::write(dop.join("aplikacia_1.0_arm64.deb"), vec![7u8; 5000]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dop.join("druha-apka_2.1_arm64.deb"), vec![9u8; 70_000]).unwrap();
        // --- so S2
        let mut posledny = (0, 0);
        let so = zostav(&ziadost(Variant::SoS2), &mut |h, n| posledny = (h, n), &zrus).unwrap();
        assert_eq!(so.cesta, ciel.join(meno_suboru(t, Variant::SoS2)));
        assert_eq!(
            (so.balikov, so.balikov_v_doplnkoch, so.domov, so.suborov),
            (1, 2, true, 4),
            "sqfs, verzie, deb, pamäť"
        );
        assert!(so.popis().contains("najnovší z 2"), "{}", so.popis());
        assert_eq!(posledny.0, posledny.1, "priebeh do 100 %");
        let p = so.popis();
        assert!(!p.contains("aplikacia") && !p.contains("druha") && !p.contains("Kino"), "{p}");
        assert!(
            std::fs::read_dir(&ciel)
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().ends_with(".cast"))
        );
        let mut f = File::open(&so.cesta).unwrap();
        let o = rozpoznaj(&mut f).unwrap().unwrap();
        let cesty: Vec<&str> = o.subory.iter().map(|p| p.cesta.as_str()).collect();
        assert!(cesty.contains(&OBRAZ_HYBRIDU) && cesty.contains(&"HYBRID/doplnky/druha-apka_2.1_arm64.deb"));
        assert!(!cesty.contains(&"HYBRID/doplnky/aplikacia_1.0_arm64.deb"), "len najnovší balík");
        assert!(cesty.iter().any(|c| c.starts_with("ORCHIDEA/NASTAVENIA/DOMOV/")));
        let sqfs_v_obraze = o.subory.iter().find(|p| p.cesta == OBRAZ_HYBRIDU).unwrap();
        let mut b = vec![0u8; sqfs.len()];
        f.seek(SeekFrom::Start(sqfs_v_obraze.posun)).unwrap();
        f.read_exact(&mut b).unwrap();
        assert_eq!(b, sqfs);
        // oba obrazy začínajú Domovom: HYBRID.TXT zo ZIP-u karty s hybridom je preč, S2 je len dlaždica
        assert!(sklenik_karta::citaj_subor(&mut f, "HYBRID.TXT").is_err());
        assert!(sklenik_karta::citaj_nastavenie(&mut f).is_ok());
        // oddiely: prvý 1 GiB od 4 MiB, druhý hneď za ním (1028 MiB), obsah + 64 MiB, zarovnané na 4 MiB
        let z = oddiel::zaznamy(&oddiel::citaj_sektor(&mut f, 0).unwrap()).unwrap();
        assert_eq!((z[0].zaciatok, z[0].dlzka, z[1].zaciatok), (8192, 2_097_152, 2_105_344));
        assert_eq!(u64::from(z[1].dlzka) % 8192, 0);
        assert!(u64::from(z[1].dlzka) * 512 >= REZERVA + 300_000 + 75_000);
        assert_eq!(f.metadata().unwrap().len(), (2_105_344 + u64::from(z[1].dlzka)) * 512);
        bez_chyb(&mut f, 0);
        let zaklad2 = bez_chyb(&mut f, 1);
        let citaj = |f: &mut File, c: &[&str]| crate::domov_karta::skusky::citaj_subor_fat32(f, zaklad2, c);
        assert_eq!(citaj(&mut f, &["HYBRID", "debian13-arm64.sqfs"]), Some(sqfs.clone()));
        assert_eq!(
            citaj(&mut f, &["HYBRID", "doplnky", "druha-apka_2.1_arm64.deb"]),
            Some(vec![9u8; 70_000])
        );
        assert!(citaj(&mut f, &["HYBRID", "doplnky", "aplikacia_1.0_arm64.deb"]).is_none());
        // v obraze nie sú tokeny ani nastavenia z PC
        assert!(sklenik_karta::citaj_subor(&mut f, "API-TOKENY.TXT").is_err());
        // --- bez S2: bez HYBRID.TXT (zo ZIP-u karty s hybridom zmazaný), na 2. oddiele len pamäť
        let bez = zostav(&ziadost(Variant::BezS2), &mut |_, _| {}, &zrus).unwrap();
        assert!(bez.cesta.ends_with(meno_suboru(t, Variant::BezS2)));
        assert_eq!((bez.balikov, bez.suborov), (0, 1));
        let mut g = File::open(&bez.cesta).unwrap();
        assert!(sklenik_karta::citaj_subor(&mut g, "HYBRID.TXT").is_err());
        let z2 = oddiel::zaznamy(&oddiel::citaj_sektor(&mut g, 0).unwrap()).unwrap();
        assert_eq!(u64::from(z2[1].dlzka), NAJMENEJ_SEKTOROV, "najmenší FAT32");
        bez_chyb(&mut g, 0);
        bez_chyb(&mut g, 1);
        // ten istý čas znova → nové meno, starý obraz ostáva
        let znova = zostav(&ziadost(Variant::BezS2), &mut |_, _| {}, &zrus).unwrap();
        assert!(znova.cesta.to_string_lossy().ends_with(" bez S2 2.img") && bez.cesta.exists());
        // obyčajný obraz nie je obraz s druhým oddielom; záloha celej karty s takým obrazom (dlhšia) tiež nie
        assert!(rozpoznaj(&mut std::io::Cursor::new(img.clone())).is_none());
        // (súbory skúšky čím menšie – Windows a NTFS bez riedkych súborov v CI)
        let mut zf = std::fs::OpenOptions::new().read(true).write(true).open(&znova.cesta).unwrap();
        assert!(rozpoznaj(&mut zf).is_some_and(|r| r.is_ok()));
        zf.set_len(zf.metadata().unwrap().len() + (64 << 20)).unwrap();
        assert!(rozpoznaj(&mut zf).is_none(), "záloha karty sa obnoví celá");
        drop(zf);
        std::fs::remove_file(&znova.cesta).unwrap();
        // --- zápis obrazu so S2 na kartu ako Zapisovač (vykonaj): prvý oddiel bez záznamu druhého, overenie
        let karta_s = |meno: &str| {
            let c = k.join(meno);
            let d = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&c)
                .unwrap();
            #[cfg(target_os = "windows")]
            crate::windows::riedky(&d);
            d.set_len(KARTA).unwrap();
            d
        };
        let mut karta = karta_s("karta.img");
        let mut prvy = vec![0u8; o.dlzka_prveho as usize];
        f.seek(SeekFrom::Start(0)).unwrap();
        f.read_exact(&mut prvy).unwrap();
        sklenik_karta::uplatni(std::slice::from_ref(&o.zaplata_mbr), 0, &mut prvy);
        assert!(o.dlzka_prveho < 1028 << 20, "zapíše sa len použitá časť prvého oddielu");
        karta.write_all(&prvy).unwrap();
        let mut spat = vec![0u8; prvy.len()];
        karta.seek(SeekFrom::Start(0)).unwrap();
        karta.read_exact(&mut spat).unwrap();
        assert_eq!(spat, prvy, "prvý oddiel bajt po bajte");
        assert_eq!(
            oddiel::zaznamy(&oddiel::citaj_sektor(&mut karta, 0).unwrap()).unwrap()[1],
            oddiel::Zaznam::default()
        );
        let v = crate::zip::druhy_oddiel_s_hybridom(
            &mut karta,
            KARTA / 512,
            0x1820_0001,
            &so.cesta,
            &[],
            None,
            t,
            &mut |_, _| {},
            &mut |d| d.sync_all(),
        );
        let zk = v.oddiel.unwrap();
        assert_eq!((zk.zaciatok, u64::from(zk.zaciatok) + u64::from(zk.dlzka)), (2_105_344, KARTA / 512));
        assert!(v.z_obrazu);
        assert_eq!(v.hybrid, Some(Ok((o.subory.len(), o.subory.iter().map(|p| p.dlzka).sum()))));
        let zk2 = bez_chyb(&mut karta, 1);
        bez_chyb(&mut karta, 0);
        let ck = |f: &mut File, c: &[&str]| crate::domov_karta::skusky::citaj_subor_fat32(f, zk2, c);
        assert_eq!(ck(&mut karta, &["HYBRID", "debian13-arm64.sqfs"]), Some(sqfs.clone()));
        assert_eq!(
            ck(&mut karta, &["HYBRID", "doplnky", "druha-apka_2.1_arm64.deb"]),
            Some(vec![9u8; 70_000])
        );
        assert!(ck(&mut karta, &["ORCHIDEA", "OBRAZ.TXT"]).is_none(), "zoznam obrazu na kartu nejde");
        let pamat = domov.subory_na_novy_oddiel().unwrap();
        for (c, d) in &pamat {
            assert_eq!(ck(&mut karta, &c.split('/').collect::<Vec<_>>()).as_ref(), Some(d), "{c}");
        }
        assert!(sklenik_karta::citaj_subor(&mut karta, "HYBRID.TXT").is_err(), "karta začína Domovom");
        // pamäť `_domov` na karte = odtlačok balíka z priečinka meraní (KLÍČ `citaj_pamat`)
        let pk = k.join("pamat-karty");
        std::fs::create_dir_all(&pk).unwrap();
        for (c, _) in &pamat {
            let d = ck(&mut karta, &c.split('/').collect::<Vec<_>>()).unwrap();
            std::fs::write(pk.join(c.rsplit('/').next().unwrap()), d).unwrap();
        }
        let (b, _) = sklenik_korene::domov::citaj_pamat(&pk).expect("KLÍČ prečíta pamäť z karty");
        assert_eq!(b.odtlacok(), domov.odtlacok);
        // nastavenia z PC pri zápise (`sadic zapis … nastavenia-pc`): API-TOKENY.TXT priamo na 1. oddiel karty
        let mut h = crate::nastavenie_krabicky::Hodnoty::default();
        h.nastav("s3_adresa", "192.0.2.10:8096");
        h.nastav("iptv_adresa", "http://192.0.2.20/zoznam.m3u");
        h.nastav("wifi", "SkusobnaSiet");
        let tokeny = crate::nastavenia_pc::text_na_kartu(&h).unwrap().unwrap();
        let p1 = 8192u64 * 512;
        oddiel::zapis_do_korena(
            &mut karta,
            p1,
            crate::nastavenie_krabicky::SUBOR_TOKENOV,
            Some(tokeny.as_bytes()),
            t,
        )
        .unwrap();
        let na_karte =
            crate::domov_karta::skusky::citaj_subor_fat32(&mut karta, p1, &["API-TOKENY.TXT"]).unwrap();
        assert_eq!(na_karte, tokeny.as_bytes());
        assert!(tokeny.contains("\r\ns3_adresa=192.0.2.10:8096\r\n") && !tokeny.contains("SkusobnaSiet"));
        bez_chyb(&mut karta, 0);
        // druhá karta: pamäť `_domov` z PC (iné meno) nahradí pamäť z obrazu – na karte len jedna, tá z PC
        let iny = crate::domov_karta::DomovZPc::z_adresara(&merania(&k, "Skúška Iné")).unwrap();
        assert_ne!(iny.odtlacok, domov.odtlacok);
        let dalsie = iny.subory_na_novy_oddiel().unwrap();
        drop(karta);
        std::fs::remove_file(k.join("karta.img")).unwrap();
        let mut karta2 = karta_s("karta2.img");
        karta2.write_all(&prvy).unwrap();
        let v2 = crate::zip::druhy_oddiel_s_hybridom(
            &mut karta2,
            KARTA / 512,
            0x1820_0002,
            &so.cesta,
            &dalsie,
            None,
            t,
            &mut |_, _| {},
            &mut |d| d.sync_all(),
        );
        let zk = v2.oddiel.unwrap();
        assert_eq!(v2.dalsie, Some(Ok(dalsie.len())));
        assert_eq!(v2.hybrid.unwrap().unwrap().0, o.subory.len() - pamat.len());
        bez_chyb(&mut karta2, 1);
        for (c, d) in &dalsie {
            let na_karte = crate::domov_karta::skusky::citaj_subor_fat32(
                &mut karta2,
                u64::from(zk.zaciatok) * 512,
                &c.split('/').collect::<Vec<_>>(),
            );
            assert_eq!(na_karte.as_ref(), Some(d), "{c}");
        }
        drop(karta2);
        std::fs::remove_file(k.join("karta2.img")).unwrap();
        // poškodený obraz na PC (zmenený bajt obrazu Debianu) – zápis na kartu to odhalí (CRC-32 zo zoznamu)
        {
            let mut w = std::fs::OpenOptions::new().write(true).open(&so.cesta).unwrap();
            w.seek(SeekFrom::Start(sqfs_v_obraze.posun + 1000)).unwrap();
            w.write_all(&[sqfs[1000] ^ 0x55]).unwrap();
        }
        let mut karta3 = karta_s("karta3.img");
        karta3.write_all(&prvy).unwrap();
        let v3 = crate::zip::druhy_oddiel_s_hybridom(
            &mut karta3,
            KARTA / 512,
            0x1820_0003,
            &so.cesta,
            &[],
            None,
            t,
            &mut |_, _| {},
            &mut |d| d.sync_all(),
        );
        assert!(v3.chyba().is_some() && v3.oddiel.is_err(), "H188 D3b: karta nie je hotová");
        let e = v3.hybrid.unwrap().unwrap_err();
        assert!(e.contains("CRC-32") && e.contains("debian13-arm64.sqfs"), "{e}");
        assert_eq!(
            oddiel::zaznamy(&oddiel::citaj_sektor(&mut karta3, 0).unwrap()).unwrap()[1],
            oddiel::Zaznam::default(),
            "H188 D3b: záznam 2. oddielu s neúplným obsahom sa nezapísal"
        );
        drop(karta3);
        std::fs::remove_file(k.join("karta3.img")).unwrap();
        // H188 D2: karta odmietne zápis balíka S2 – meno balíka nie je v žiadnej chybe; záznam 2. oddielu nie je
        {
            let mut w = std::fs::OpenOptions::new().write(true).open(&so.cesta).unwrap();
            w.seek(SeekFrom::Start(sqfs_v_obraze.posun + 1000)).unwrap();
            w.write_all(&[sqfs[1000]]).unwrap();
        }
        let mut karta4 = Odmietne { f: karta_s("karta4.img") };
        karta4.f.write_all(&prvy).unwrap();
        let v4 = crate::zip::druhy_oddiel_s_hybridom(
            &mut karta4,
            KARTA / 512,
            0x1820_0004,
            &so.cesta,
            &[],
            None,
            t,
            &mut |_, _| {},
            &mut |d| d.f.sync_all(),
        );
        let chyby = format!("{:?} {:?} {:?} {:?}", v4.oddiel, v4.hybrid, v4.dalsie, v4.chyba());
        assert!(chyby.contains(crate::zip::BALIK_S2) && chyby.contains("zapíšte znova"), "{chyby}");
        assert!(!chyby.contains(".deb") && !chyby.contains("druha-apka"), "meno balíka v chybe: {chyby}");
        assert_eq!(
            oddiel::zaznamy(&oddiel::citaj_sektor(&mut karta4.f, 0).unwrap()).unwrap()[1],
            oddiel::Zaznam::default()
        );
        drop(karta4);
        std::fs::remove_file(k.join("karta4.img")).unwrap();
        // H188 D3c: zdroj 2. oddielu – „so S2“ má S2, „bez S2“ nie; D3a: malá karta sa odmietne vopred
        assert_eq!(crate::zip::zdroj_druheho(&so.cesta), (4, true));
        assert_eq!(crate::zip::zdroj_druheho(&bez.cesta), (1, false));
        assert_eq!(crate::zip::zdroj_druheho(&iba_img), (0, false));
        assert!(over_miesto_karty(o.koniec_prveho, 3 << 30).unwrap_err().contains("väčšiu kartu"));
        assert!(over_miesto_karty(o.koniec_prveho, KARTA).is_ok());
        assert!(o.so_s2 && !rozpoznaj(&mut g).unwrap().unwrap().so_s2);
        // staré obrazy sa nemažú, len spočítajú
        let (n, b) = stare_obrazy(&ciel);
        assert_eq!((n, b), (2, so.velkost + bez.velkost));
        assert!(riadok_starych(&ciel).contains("2 starších obrazov"));
        drop((f, g));
        let _ = std::fs::remove_dir_all(&k);
    }

    #[test]
    fn zoznam_pevnej_dlzky_a_rozbor() {
        let mut p = vec![
            PolozkaObrazu { cesta: "HYBRID/a.sqfs".into(), posun: 0, dlzka: 5, crc: 0 },
            PolozkaObrazu { cesta: "ORCHIDEA/NASTAVENIA/DOMOV/x".into(), posun: 0, dlzka: 0, crc: 0 },
        ];
        let n = text_obsahu(Variant::SoS2, &p).len();
        p[0].posun = 0x4080_0000;
        p[0].crc = 0xdead_beef;
        let t = text_obsahu(Variant::SoS2, &p);
        assert_eq!(t.len(), n, "tá istá dĺžka pred zápisom aj po ňom");
        assert_eq!(rozober_obsah(&t).unwrap(), p);
        assert!(rozober_obsah("iny text\r\n").is_err());
        assert!(rozober_obsah(&t.replace("HYBRID/a.sqfs", "../a")).is_err());
        assert!(rozober_obsah(&t.replace(";deadbeef;", ";zzadbeef;")).is_err());
    }
}

//! **Doplnky médií – strana správcu systému (KLÍČ)** pre balík `lyra-doplnky` (klient verejného protokolu doplnkov
//! médií, manifest.json; úloha D-DOPLNKY, 5. 12. 2026). Obrazovky (pridať, zoznam, katalógy, hľadanie) urobí C;
//! tu je uloženie zbierky, klient cez sieť KLÍČA a skúška z príkazového riadka.
//!
//! - **Uloženie zbierky na karte** ([`SuborDoplnkov`] – `UlozenieDoplnkov`): priečinok `DOPLNKY/` na tom istom
//!   oddiele karty ako `S3/`, `IPTV/` a `DOMOV/` (druhý oddiel FAT32 spúšťacieho disku, inak prvý – R420, R429;
//!   X96 = USB kľúč, vnútorná pamäť nikdy), pripojený **len na čas čítania alebo zápisu** a len pre root (súbory
//!   0600, priečinok 0700). FAT nemá premenovanie odolné voči výpadku (prepis cieľa sú dve zmeny adresára), preto
//!   **rovnaký spôsob ako tokeny S3 (R429)**: dva sloty `zbierka-1` a `zbierka-2` s poradovým číslom a CRC-32 –
//!   zápis ide do staršieho slotu, potom `fsync` súboru aj priečinka; čítanie vezme platný slot s vyšším číslom.
//!   Výpadok počas zápisu nechá predošlú zbierku celú, nikdy pol zápisu. Strop je vlastný ([`NAJVIAC_BAJTOV`],
//!   4 MiB) – slot S3 berie 64 KiB a zbierka s manifestmi (zoznamy katalógov a žánrov) býva väčšia.
//! - **Súkromie:** zápis zbierky obsahuje **celé adresy doplnkov aj s tokenmi** v ceste → nikdy do záznamu, zberača
//!   meraní ani do textov chýb; von ide len `Zbierka::suhrn` (počty) a `AdresaDoplnku::oznacenie` (hostiteľ
//!   a odtlačok). Chyby uloženia nemajú obsah súboru, chyby príkazu neopakujú argumenty.
//! - **Klient cez sieť KLÍČA** ([`klient_siete`]): `https://` len so zoznamom autorít Mozilla a **časom zo siete**
//!   (R435, ako S3 a IPTV) – bez času chyba [`BEZ_CASU`] a nič sa nepošle (HTTPS pred SNTP nič neoverí; krabička
//!   nemá hodiny s batériou). Mená prekladá vlastné DNS (`orchidea_siet::dns::Prekladac`) so servermi
//!   z `/etc/resolv.conf`, ktorý proces 1 zapíše z prenájmu DHCP (R268). Nový klient pre každú prácu (čas v overovači).
//! - **Skúška z príkazového riadka** ([`prikaz`]): `klic --doplnky zoznam | pridaj <adresa> | odober <číslo> |
//!   katalogy | hladaj <text>` – výstup len mená, verzie, označenia (`hostiteľ #odtlačok`) a počty, nikdy celé adresy.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::net::IpAddr;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Instant;

use lyra_doplnky::{
    AdresaDoplnku, DefiniciaKatalogu, Doplnok, Klient, PrenosSiete, StranaKatalogu, UlozenieDoplnkov,
    Zbierka, ZiadostKatalogu,
};
use orchidea_siet::{dns, http};

use crate::s3::{MiestoS3, OddielKarty, Otvorene};

/// Priečinok zbierky doplnkov na oddiele karty (vedľa `S3/`, `IPTV/` a `DOMOV/`).
pub const PRIECINOK_DOPLNKOV: &str = "DOPLNKY";
/// Meno zápisu – sloty `zbierka-1` a `zbierka-2`.
const ZAPIS: &str = "zbierka";
/// Najväčší zápis zbierky (64 doplnkov s manifestmi; súbor sa číta celý do pamäte).
pub const NAJVIAC_BAJTOV: usize = 4 << 20;
/// Slot: značka, poradové číslo (u64), dĺžka údajov (u32), údaje, CRC-32 všetkého pred ním (u32); všetko LE –
/// tvar R429 (S3) s vlastnou značkou a stropom.
const ZNACKA_SLOTU: &[u8; 4] = b"ODP\x01";
const HLAVICKA_SLOTU: usize = 4 + 8 + 4;
/// Chyba klienta bez času zo siete.
pub const BEZ_CASU: &str = "čas zo siete ešte nie je";
/// Najviac katalógov v jednom príkaze `katalogy` (každý je jedna požiadavka – chladný systém).
const NAJVIAC_KATALOGOV: usize = 32;
/// Najviac mien položiek v riadku katalógu.
const MIEN_V_RIADKU: usize = 3;

// ---------------------------------------------------------------------------------------------------------------
// Dva sloty s poradovým číslom a CRC-32 (spôsob R429)
// ---------------------------------------------------------------------------------------------------------------

/// Obsah slotu na zápis: hlavička, údaje, CRC-32 (ISO 3309, ten istý ako v PNG – `orchidea-pismo`).
fn zakoduj_slot(poradie: u64, udaje: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(HLAVICKA_SLOTU + udaje.len() + 4);
    v.extend_from_slice(ZNACKA_SLOTU);
    v.extend_from_slice(&poradie.to_le_bytes());
    v.extend_from_slice(&(udaje.len() as u32).to_le_bytes());
    v.extend_from_slice(udaje);
    let c = orchidea_pismo::png::crc32(&v);
    v.extend_from_slice(&c.to_le_bytes());
    v
}

/// Platný slot → (poradové číslo, údaje); poškodený, neúplný, priveľký alebo cudzí → `None`.
fn rozober_slot(d: &[u8]) -> Option<(u64, &[u8])> {
    if d.len() < HLAVICKA_SLOTU + 4 || &d[..4] != ZNACKA_SLOTU {
        return None;
    }
    let poradie = u64::from_le_bytes(d[4..12].try_into().ok()?);
    let dlzka = u32::from_le_bytes(d[12..16].try_into().ok()?) as usize;
    if dlzka > NAJVIAC_BAJTOV || d.len() != HLAVICKA_SLOTU + dlzka + 4 {
        return None;
    }
    let (obsah, c) = d.split_at(HLAVICKA_SLOTU + dlzka);
    (orchidea_pismo::png::crc32(obsah) == u32::from_le_bytes(c.try_into().ok()?))
        .then(|| (poradie, &obsah[HLAVICKA_SLOTU..]))
}

fn cesta_slotu(priecinok: &Path, i: u8) -> PathBuf {
    priecinok.join(format!("{ZAPIS}-{i}"))
}

/// Čo je v slotoch: platné (číslo slotu, poradie, údaje), počet nájdených súborov a posledná chyba čítania.
/// Nečitateľný slot sa berie ako neplatný – druhý platný sa použije.
struct Sloty {
    platne: Vec<(u8, u64, Vec<u8>)>,
    subory: usize,
    chyba: Option<io::Error>,
}

fn sloty(priecinok: &Path) -> Sloty {
    let mut s = Sloty { platne: Vec::new(), subory: 0, chyba: None };
    for i in [1u8, 2] {
        let mut d = Vec::new();
        let precitane = File::open(cesta_slotu(priecinok, i))
            .and_then(|f| f.take((HLAVICKA_SLOTU + NAJVIAC_BAJTOV + 4 + 1) as u64).read_to_end(&mut d));
        match precitane {
            Ok(_) => s.subory += 1,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => {
                s.subory += 1;
                s.chyba = Some(e);
                continue;
            }
        }
        if let Some((p, u)) = rozober_slot(&d) {
            s.platne.push((i, p, u.to_vec()));
        }
    }
    s
}

fn privela() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("priveľa údajov (najviac {} MiB)", NAJVIAC_BAJTOV >> 20),
    )
}

/// Zapíše údaje do staršieho (alebo neplatného) slotu s poradovým číslom o 1 vyšším než najvyššie platné, práva
/// 0600, `fsync` súboru aj priečinka. Najnovší platný slot sa nikdy neprepisuje. Vráti nové poradové číslo.
fn zapis_slot(priecinok: &Path, udaje: &[u8]) -> io::Result<u64> {
    if udaje.len() > NAJVIAC_BAJTOV {
        return Err(privela());
    }
    let s = sloty(priecinok);
    let najnovsi = s.platne.iter().max_by_key(|x| x.1);
    let poradie = najnovsi.map_or(1, |x| x.1 + 1);
    let ciel = match najnovsi {
        Some((1, ..)) => 2,
        _ => 1,
    };
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(cesta_slotu(priecinok, ciel))?;
    // starší súbor mohol mať iné práva (na FAT ich aj tak určujú voľby pripojenia – fmask=0177)
    let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
    f.write_all(&zakoduj_slot(poradie, udaje))?;
    f.sync_all()?;
    drop(f);
    // nové meno súboru (prvý zápis) musí prežiť výpadok – priečinok tiež; FAT/vfat to vie
    if let Ok(d) = File::open(priecinok) {
        let _ = d.sync_all();
    }
    Ok(poradie)
}

// ---------------------------------------------------------------------------------------------------------------
// Miesto na karte a uloženie zbierky
// ---------------------------------------------------------------------------------------------------------------

/// Miesto zbierky na karte – priečinok `DOPLNKY/` (oddiel sa pripojí len na čas čítania alebo zápisu, ako `S3/`);
/// H76: `ORCHIDEA/NASTAVENIA/DOPLNKY/` na 2. oddiele ([`crate::nastavenia_oddiel`]).
#[derive(Debug, Clone)]
pub struct MiestoDoplnkov(pub OddielKarty);

impl MiestoS3 for MiestoDoplnkov {
    fn otvor(&self) -> io::Result<Otvorene> {
        crate::nastavenia_oddiel::otvor(&self.0, PRIECINOK_DOPLNKOV)
    }
}

/// Karta tohto procesu – disk s nastavením ORCHIDEA (ako S3 a IPTV, [`crate::s3::disk_karty`]).
pub fn karta() -> Result<MiestoDoplnkov, String> {
    let disk = crate::s3::disk_karty().ok_or("karta s nastavením ORCHIDEA nie je")?;
    OddielKarty::spustacieho_disku(&disk).map(MiestoDoplnkov).map_err(|e| format!("karta: {e}"))
}

/// Zbierka doplnkov na karte – [`UlozenieDoplnkov`] pre `lyra_doplnky::Zbierka`. Chýbajúci zápis = prázdna
/// zbierka; poškodený (žiadny platný slot) = chyba bez obsahu súboru.
#[derive(Debug, Clone)]
pub struct SuborDoplnkov<M: MiestoS3> {
    miesto: M,
}

impl<M: MiestoS3> SuborDoplnkov<M> {
    pub fn nove(miesto: M) -> Self {
        SuborDoplnkov { miesto }
    }
}

impl<M: MiestoS3> UlozenieDoplnkov for SuborDoplnkov<M> {
    fn nacitaj(&mut self) -> io::Result<Option<String>> {
        let o = self.miesto.otvor()?;
        let s = sloty(o.priecinok());
        match s.platne.into_iter().max_by_key(|x| x.1) {
            Some((_, _, u)) if u.is_empty() => Ok(None),
            Some((_, _, u)) => String::from_utf8(u)
                .map(Some)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "zápis na karte nie je text UTF-8")),
            None => match s.chyba {
                Some(e) => Err(e),
                None if s.subory > 0 => Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "na karte nie je platný zápis (poškodený)",
                )),
                None => Ok(None),
            },
        }
    }

    fn uloz(&mut self, text: &str) -> io::Result<()> {
        if text.len() > NAJVIAC_BAJTOV {
            return Err(privela());
        }
        let o = self.miesto.otvor()?;
        zapis_slot(o.priecinok(), text.as_bytes()).map(|_| ())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Klient cez sieť KLÍČA
// ---------------------------------------------------------------------------------------------------------------

/// Servery DNS zo `/etc/resolv.conf` (riadky `nameserver <adresa>`; komentáre `#` a `;`).
pub fn servery_dns(resolv: &str) -> Vec<IpAddr> {
    resolv
        .lines()
        .map(|r| r.split(['#', ';']).next().unwrap_or("").trim())
        .filter_map(|r| r.strip_prefix("nameserver"))
        .filter(|a| a.starts_with(char::is_whitespace))
        .filter_map(|a| a.trim().parse::<IpAddr>().ok())
        .filter(|a| !a.is_unspecified())
        .collect()
}

/// Prekladač mien KLÍČA: vlastné DNS (`dns::Prekladac`, otázky A cez UDP) so servermi z `/etc/resolv.conf`.
/// H52: cez spoločnú pamäť procesu (`orchidea_siet::odolnost`) – posledná známa adresa po dočasnom zlyhaní,
/// opakovanie bez nej; meno, ktoré neexistuje (NXDOMAIN), hneď chyba.
pub fn prekladac_klica() -> lyra_doplnky::klient::Prekladac {
    let mut prekladac =
        dns::Prekladac::novy(servery_dns(&fs::read_to_string("/etc/resolv.conf").unwrap_or_default()));
    let od = Instant::now();
    Box::new(move |meno: &str| {
        orchidea_siet::odolnost::preloz_odolne(
            meno,
            &mut |m| crate::internet::preloz(&mut prekladac, m, od),
            &|e: &dns::ChybaPrekladu| {
                !matches!(e, dns::ChybaPrekladu::Neexistuje(_) | dns::ChybaPrekladu::ZleMeno(_))
            },
        )
        .map_err(http::Chyba::Preklad)
    })
}

/// Klient doplnkov: `https` = treba overenie servera (zoznam autorít Mozilla s časom `cas`); bez času chyba
/// [`BEZ_CASU`]. Bez `https` len `http://` (domáca sieť) – `https://` potom skončí chybou, nikdy bez overenia.
pub fn klient_s_casom(
    cas: Option<i64>,
    https: bool,
    preloz: lyra_doplnky::klient::Prekladac,
) -> Result<Klient, &'static str> {
    Ok(Klient::novy(Box::new(prenos_s_casom(cas, https, preloz)?)))
}

/// Prenos cez sieť KLÍČA (pre klienta doplnkov aj plagáty – H31): `https` = overenie servera so zoznamom autorít
/// Mozilla a časom `cas`; bez času chyba [`BEZ_CASU`]. Bez `https` len `http://`.
pub fn prenos_s_casom(
    cas: Option<i64>,
    https: bool,
    preloz: lyra_doplnky::klient::Prekladac,
) -> Result<PrenosSiete, &'static str> {
    let overenie: Option<Box<dyn orchidea_siet::tls::Overovac + Send + Sync>> = if https {
        let (o, _) = orchidea_siet::x509::Overenie::mozilla(cas.ok_or(BEZ_CASU)?);
        Some(Box::new(o))
    } else {
        None
    };
    Ok(PrenosSiete::novy(overenie).s_prekladom(preloz))
}

/// Prenos cez sieť KLÍČA (R435): pri `https` počká na čas zo siete najviac 30 s – len mimo vlákna kreslenia.
pub fn prenos_siete(https: bool) -> Result<PrenosSiete, &'static str> {
    let cas = if https { crate::s3::cakaj_na_cas() } else { None };
    prenos_s_casom(cas, https, prekladac_klica())
}

/// Klient cez sieť KLÍČA (R435): pri `https` počká na čas zo siete najviac 30 s ([`crate::s3::cakaj_na_cas`]).
pub fn klient_siete(https: bool) -> Result<Klient, &'static str> {
    let cas = if https { crate::s3::cakaj_na_cas() } else { None };
    klient_s_casom(cas, https, prekladac_klica())
}

/// Čas zo siete hneď (bez čakania) – len na hlásenie, že sa naň čaká.
fn cas_hned() -> Option<i64> {
    let teraz =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    crate::s3::cas_pre_overenie(teraz, crate::aktualizacia::cas() as i64)
}

/// H59: dodatok súhrnného riadka záznamu „, spojenia nové X, znova Y“ (odpovede na novom a na znovu použitom
/// spojení z bazéna procesu) – len čísla, nikdy adresy; prenos bez počítadiel (skúšky, bez siete) nič nepridá.
pub fn text_spojeni((nove, znova): (usize, usize)) -> String {
    if nove + znova == 0 { String::new() } else { format!(", spojenia nové {nove}, znova {znova}") }
}

/// Niektorý zapnutý doplnok zbierky je na `https://`.
pub fn potrebuje_https(z: &Zbierka) -> bool {
    z.doplnky().iter().any(|d| d.zapnuty && d.adresa().zabezpecena())
}

// ---------------------------------------------------------------------------------------------------------------
// Skúška z príkazového riadka: `klic --doplnky …`
// ---------------------------------------------------------------------------------------------------------------

const POUZITIE: &str = "použitie: klic --doplnky <príkaz> [--priecinok <cesta> | --oddiel <zariadenie FAT>]
  zoznam            doplnky v zbierke (meno, verzia, hostiteľ #odtlačok, počty)
  pridaj <adresa>   pridá doplnok z adresy …/manifest.json; „pridaj -“ alebo bez adresy = adresa z 1. riadka vstupu
  odober <číslo>    odoberie doplnok (číslo zo zoznamu)
  katalogy          prvé strany katalógov na prehľad (počty položiek)
  hladaj <text>     hľadanie vo všetkých katalógoch s hľadaním
zbierka je na karte (DOPLNKY/); --priecinok = obyčajný priečinok (skúška na počítači), --oddiel = oddiel FAT";

/// Príkaz `klic --doplnky …`. `Debug` adresu ani text hľadania neukáže.
#[derive(Clone, PartialEq, Eq)]
enum Prikaz {
    Zoznam,
    /// `None` = adresa zo štandardného vstupu (nie je v zozname procesov ani v histórii príkazov)
    Pridaj(Option<String>),
    /// číslo zo zoznamu (od 1)
    Odober(usize),
    Katalogy,
    Hladaj(String),
}

impl std::fmt::Debug for Prikaz {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Prikaz::Zoznam => write!(f, "Zoznam"),
            Prikaz::Pridaj(a) => write!(f, "Pridaj({})", if a.is_some() { "‹adresa›" } else { "zo vstupu" }),
            Prikaz::Odober(n) => write!(f, "Odober({n})"),
            Prikaz::Katalogy => write!(f, "Katalogy"),
            Prikaz::Hladaj(t) => write!(f, "Hladaj({} znakov)", t.chars().count()),
        }
    }
}

/// Kde je zbierka.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Miesto {
    /// karta s nastavením ORCHIDEA ([`karta`])
    Karta,
    /// obyčajný priečinok (skúška na počítači)
    Priecinok(PathBuf),
    /// oddiel FAT (napr. `/dev/sda2`, obraz cez loop) – pripojí sa ako karta
    Oddiel(String),
}

/// Argumenty za `--doplnky`. Chyby **nikdy neopakujú argumenty** (adresa s tokenom mohla prísť bez `pridaj`).
fn rozober_argumenty(a: &[String]) -> Result<(Prikaz, Miesto), String> {
    let mut miesto = Miesto::Karta;
    let mut poradie = Vec::new();
    let mut it = a.iter().skip_while(|x| *x != "--doplnky").skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--priecinok" => {
                miesto = Miesto::Priecinok(PathBuf::from(it.next().ok_or("--priecinok bez cesty")?));
            }
            "--oddiel" => miesto = Miesto::Oddiel(it.next().ok_or("--oddiel bez zariadenia")?.clone()),
            _ => poradie.push(x.as_str()),
        }
    }
    let (prikaz, zvysok) = poradie.split_first().ok_or("chýba príkaz")?;
    let bez_parametrov = |p: Prikaz| {
        if zvysok.is_empty() { Ok(p) } else { Err(format!("príkaz „{prikaz}“ nemá parametre")) }
    };
    let p = match *prikaz {
        "zoznam" => bez_parametrov(Prikaz::Zoznam)?,
        "katalogy" | "katalógy" => bez_parametrov(Prikaz::Katalogy)?,
        "pridaj" => match zvysok {
            [] | ["-"] => Prikaz::Pridaj(None),
            [adresa] => Prikaz::Pridaj(Some(adresa.to_string())),
            _ => return Err("pridaj: jedna adresa (alebo „-“ = zo vstupu)".into()),
        },
        "odober" => match zvysok {
            [n] => Prikaz::Odober(
                n.parse::<usize>()
                    .ok()
                    .filter(|n| *n >= 1)
                    .ok_or("odober: číslo doplnku zo zoznamu (od 1)")?,
            ),
            _ => return Err("odober: jedno číslo doplnku zo zoznamu".into()),
        },
        "hladaj" | "hľadaj" => {
            let t = zvysok.join(" ");
            if t.trim().is_empty() {
                return Err("hladaj: chýba text".into());
            }
            Prikaz::Hladaj(t)
        }
        _ => return Err("neznámy príkaz".into()),
    };
    Ok((p, miesto))
}

/// Text od doplnku na výstup: bez riadiacich znakov, najviac `najviac` znakov.
fn cisty(t: &str, najviac: usize) -> String {
    let mut s: String = t
        .chars()
        .map(|z| if z.is_control() { ' ' } else { z })
        .take(najviac)
        .collect::<String>()
        .trim()
        .into();
    if t.chars().count() > najviac {
        s.push('…');
    }
    s
}

/// „1 položka“, „3 položky“, „7 položiek“.
fn poloziek(n: usize) -> String {
    match n {
        1 => "1 položka".into(),
        2..=4 => format!("{n} položky"),
        _ => format!("{n} položiek"),
    }
}

/// Riadok doplnku: číslo, meno, verzia, označenie (hostiteľ #odtlačok), stav a počty – nikdy adresa.
fn riadok_doplnku(i: usize, d: &Doplnok) -> String {
    let m = &d.manifest;
    let mut t = format!(
        "{}. {} {} · {} · {} · katalógy {}",
        i + 1,
        cisty(&m.nazov, 60),
        cisty(&m.verzia, 20),
        d.adresa().oznacenie(),
        if d.zapnuty { "zapnutý" } else { "vypnutý" },
        m.katalogy.len()
    );
    if !d.adresa().zabezpecena() {
        t += " · bez šifrovania (http – len domáca sieť)";
    }
    if m.napovedy.p2p {
        t += " · P2P (torrenty sa neprehrajú)";
    }
    if m.napovedy.dospely {
        t += " · pre dospelých";
    }
    if m.napovedy.vyzaduje_nastavenie {
        t += " · vyžaduje nastavenie";
    }
    t
}

/// „1. Filmy · movie „Top““ – doplnok a katalóg.
fn nazov_katalogu(i: usize, d: &Doplnok, typ: &str, nazov: &str) -> String {
    format!("{}. {} · {} „{}“", i + 1, cisty(&d.manifest.nazov, 40), cisty(typ, 20), cisty(nazov, 40))
}

/// Počet položiek strany a prvé mená.
fn obsah_strany(s: &StranaKatalogu) -> String {
    let mena: Vec<String> = s.polozky.iter().take(MIEN_V_RIADKU).map(|p| cisty(&p.nazov, 40)).collect();
    if mena.is_empty() {
        poloziek(s.pocet())
    } else {
        format!("{} – {}", poloziek(s.pocet()), mena.join(", "))
    }
}

/// Továreň klienta: `true` = treba `https://` (overenie s časom zo siete).
type Tovaren<'a> = dyn FnMut(bool) -> Result<Klient, &'static str> + 'a;

/// Vykoná príkaz nad zbierkou `u`; výstup do `von`. Vráti kód procesu (0 = v poriadku, 1 = chyba).
fn vykonaj(p: &Prikaz, u: &mut dyn UlozenieDoplnkov, klient: &mut Tovaren<'_>, von: &mut dyn Write) -> i32 {
    match beh(p, u, klient, von) {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(von, "DOPLNKY CHYBA {e}");
            1
        }
    }
}

/// Texty chýb sú len z `lyra_doplnky::Chyba` (bez adries) a z pevných viet.
fn beh(
    p: &Prikaz,
    u: &mut dyn UlozenieDoplnkov,
    klient: &mut Tovaren<'_>,
    von: &mut dyn Write,
) -> Result<(), String> {
    let mut z = Zbierka::nacitaj(u).map_err(|e| e.to_string())?;
    match p {
        Prikaz::Zoznam => {
            if z.is_empty() {
                let _ = writeln!(von, "DOPLNKY zbierka je prázdna – klic --doplnky pridaj <adresa>");
            }
            for (i, d) in z.doplnky().iter().enumerate() {
                let _ = writeln!(von, "DOPLNKY {}", riadok_doplnku(i, d));
            }
        }
        Prikaz::Pridaj(adresa) => {
            let adresa =
                adresa.as_deref().map(str::trim).filter(|a| !a.is_empty()).ok_or("adresa doplnku chýba")?;
            let a = AdresaDoplnku::rozober(adresa).map_err(|e| e.to_string())?;
            if z.najdi(&a).is_some() {
                return Err("doplnok s touto adresou už je v zbierke".into());
            }
            let mut k = klient(a.zabezpecena())?;
            let i = k.pridaj(&mut z, adresa).map_err(|e| e.to_string())?;
            z.uloz(u).map_err(|e| format!("doplnok sa nepridal – {e}"))?;
            let d = &z.doplnky()[i];
            let _ = writeln!(von, "DOPLNKY pridaný {}", riadok_doplnku(i, d));
            if !d.manifest.upozornenia.is_empty() {
                let _ = writeln!(
                    von,
                    "DOPLNKY manifest: odchýlky od popisu protokolu {}",
                    d.manifest.upozornenia.len()
                );
            }
        }
        Prikaz::Odober(n) => {
            let d = z.odober(n - 1).ok_or_else(|| format!("doplnok č. {n} v zbierke nie je"))?;
            z.uloz(u).map_err(|e| format!("doplnok sa neodobral – {e}"))?;
            let _ = writeln!(
                von,
                "DOPLNKY odobraný {n}. {} · {}",
                cisty(&d.manifest.nazov, 60),
                d.adresa().oznacenie()
            );
        }
        Prikaz::Katalogy => {
            let katalogy: Vec<(usize, &DefiniciaKatalogu)> = z.katalogy_prehladu(None);
            if katalogy.is_empty() {
                let _ = writeln!(von, "DOPLNKY žiadny zapnutý doplnok nemá katalóg na prehľad");
            } else {
                let mut k = klient(potrebuje_https(&z))?;
                let _ = writeln!(von, "DOPLNKY katalógy na prehľad: {}", katalogy.len());
                // H59: počty spojení len za strany katalógov
                let _ = k.spojenia();
                let (mut spolu, mut chyb) = (0, 0);
                for &(i, kat) in katalogy.iter().take(NAJVIAC_KATALOGOV) {
                    let d = &z.doplnky()[i];
                    let co = nazov_katalogu(i, d, &kat.typ, &kat.nazov);
                    match k.katalog(d, &ZiadostKatalogu::prehlad(kat)) {
                        Ok(s) => {
                            spolu += s.pocet();
                            let _ = writeln!(von, "DOPLNKY {co}: {}", obsah_strany(&s));
                        }
                        Err(e) => {
                            chyb += 1;
                            let _ = writeln!(von, "DOPLNKY {co}: CHYBA {e}");
                        }
                    }
                }
                if katalogy.len() > NAJVIAC_KATALOGOV {
                    let _ = writeln!(
                        von,
                        "DOPLNKY ďalšie katalógy ({}) sa nepýtali – najviac {NAJVIAC_KATALOGOV} naraz",
                        katalogy.len() - NAJVIAC_KATALOGOV
                    );
                }
                let _ = writeln!(
                    von,
                    "DOPLNKY spolu: {}, chýb {chyb}{}",
                    poloziek(spolu),
                    text_spojeni(k.spojenia())
                );
            }
        }
        Prikaz::Hladaj(text) => {
            let n = z.katalogy_hladania(None).len();
            if n == 0 {
                let _ = writeln!(von, "DOPLNKY žiadny zapnutý doplnok nemá katalóg s hľadaním");
            } else {
                let mut k = klient(potrebuje_https(&z))?;
                let v = k.hladaj(&z, text, None);
                let _ = writeln!(von, "DOPLNKY hľadanie v katalógoch: {n}");
                let mut spolu = 0;
                for (i, najdene) in &v.polozky {
                    let d = &z.doplnky()[*i];
                    let nazov = d
                        .manifest
                        .katalog(&najdene.typ_katalogu, &najdene.id_katalogu)
                        .map_or(najdene.id_katalogu.as_str(), |kat| kat.nazov.as_str());
                    spolu += najdene.strana.pocet();
                    let _ = writeln!(
                        von,
                        "DOPLNKY {}: {}",
                        nazov_katalogu(*i, d, &najdene.typ_katalogu, nazov),
                        obsah_strany(&najdene.strana)
                    );
                }
                for (i, e) in &v.chyby {
                    let d = &z.doplnky()[*i];
                    let _ = writeln!(von, "DOPLNKY {}. {}: CHYBA {e}", i + 1, cisty(&d.manifest.nazov, 40));
                }
                let _ = writeln!(
                    von,
                    "DOPLNKY spolu: {}, chýb {}{}",
                    poloziek(spolu),
                    v.chyby.len(),
                    text_spojeni(k.spojenia())
                );
            }
        }
    }
    let _ = writeln!(von, "DOPLNKY {}", z.suhrn());
    Ok(())
}

/// Adresa doplnku z prvého riadka štandardného vstupu.
fn adresa_zo_vstupu() -> io::Result<String> {
    let mut r = String::new();
    io::stdin().lock().take(16 * 1024).read_line(&mut r)?;
    Ok(r.trim().to_string())
}

/// `klic --doplnky <príkaz> …` (pozri [`POUZITIE`]). Vráti kód procesu: 0 = v poriadku, 1 = chyba, 2 = zlé argumenty.
pub fn prikaz(argumenty: &[String]) -> i32 {
    let (p, miesto) = match rozober_argumenty(argumenty) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("DOPLNKY {e}\n{POUZITIE}");
            return 2;
        }
    };
    let p = match p {
        Prikaz::Pridaj(None) => match adresa_zo_vstupu() {
            Ok(a) => Prikaz::Pridaj(Some(a)),
            Err(e) => {
                println!("DOPLNKY CHYBA vstup: {e}");
                return 1;
            }
        },
        p => p,
    };
    let mut u: Box<dyn UlozenieDoplnkov> = match miesto {
        Miesto::Karta => match karta() {
            Ok(m) => Box::new(SuborDoplnkov::nove(m)),
            Err(e) => {
                println!("DOPLNKY CHYBA {e}");
                return 1;
            }
        },
        Miesto::Priecinok(c) => Box::new(SuborDoplnkov::nove(crate::s3::Priecinok(c))),
        Miesto::Oddiel(o) => Box::new(SuborDoplnkov::nove(MiestoDoplnkov(OddielKarty { oddiely: vec![o] }))),
    };
    let mut klient = |https: bool| {
        if https && cas_hned().is_none() {
            println!("DOPLNKY čakám na čas zo siete (najviac 30 s)…");
        }
        klient_siete(https)
    };
    vykonaj(&p, &mut *u, &mut klient, &mut io::stdout())
}

#[cfg(test)]
mod skusky {
    use std::io::Cursor;
    use std::sync::{Arc, Mutex};

    use lyra_doplnky::{Chyba, Odpoved, Prenos};
    use orchidea_siet::http::{Hlavicka, Url};

    use super::*;

    const TAJNA: &str = "https://doplnok.example/tajny-token-123/manifest.json";
    const ZAKLAD: &str = "https://doplnok.example/tajny-token-123";
    const TAJNE: &str = "tajny-token-123";
    const MANIFEST: &str = r#"{"id":"a.filmy","version":"1.0.0","name":"Filmy","description":"d",
        "types":["movie","series"],"idPrefixes":["tt"],"resources":["catalog","meta","stream"],
        "catalogs":[{"type":"movie","id":"top","name":"Top","extra":[{"name":"search"},{"name":"skip"}]},
                    {"type":"series","id":"nove","name":"Nové"}]}"#;

    fn priecinok(meno: &str) -> crate::s3::Priecinok {
        let d = std::env::temp_dir().join(format!("doplnky-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        crate::s3::Priecinok(d)
    }

    fn zbierka(cesty: &[&str]) -> Zbierka {
        let mut z = Zbierka::nova();
        for c in cesty {
            let a = AdresaDoplnku::rozober(&format!("https://doplnok.example/{c}/manifest.json")).unwrap();
            let m = lyra_doplnky::Manifest::z_bajtov(MANIFEST.as_bytes()).unwrap();
            z.pridaj(Doplnok::novy(a, m)).unwrap();
        }
        z
    }

    /// Poradové čísla platných slotov (1, 2).
    fn poradia(d: &Path) -> [Option<u64>; 2] {
        [1, 2].map(|i| fs::read(cesta_slotu(d, i)).ok().and_then(|b| rozober_slot(&b).map(|s| s.0)))
    }

    #[test]
    fn slot_kodovanie() {
        let s = zakoduj_slot(7, b"LYRA-DOPLNKY 1\n");
        assert_eq!(rozober_slot(&s), Some((7, &b"LYRA-DOPLNKY 1\n"[..])));
        assert_eq!(rozober_slot(&s[..s.len() - 1]), None, "neúplný");
        let mut zly = s.clone();
        zly[20] ^= 1;
        assert_eq!(rozober_slot(&zly), None, "zlé CRC");
        assert_eq!(rozober_slot(b"LYRA-DOPLNKY 1\nD\t1\t"), None, "cudzí obsah");
        let mut s3 = s.clone();
        s3[..4].copy_from_slice(b"OS3\x01");
        assert_eq!(rozober_slot(&s3), None, "slot S3 nie je zbierka");
    }

    #[test]
    fn ulozenie_a_nacitanie_zbierky() {
        let p = priecinok("ulozenie");
        let mut u = SuborDoplnkov::nove(p.clone());
        // chýbajúci zápis = prázdna zbierka
        assert_eq!(u.nacitaj().unwrap(), None);
        assert!(Zbierka::nacitaj(&mut u).unwrap().is_empty());
        let mut z = zbierka(&["filmy-tajny-token-123", "druhy"]);
        z.zapni(1, false);
        z.uloz(&mut u).unwrap();
        assert_eq!(u.nacitaj().unwrap(), Some(z.zapis()));
        let n = Zbierka::nacitaj(&mut u).unwrap();
        assert_eq!(n.len(), 2);
        assert_eq!(n.doplnky()[0].adresa(), z.doplnky()[0].adresa());
        assert!(!n.doplnky()[1].zapnuty);
        assert_eq!(n.suhrn(), z.suhrn());
        // sloty sa striedajú: 1 → 2 → 1
        assert_eq!(poradia(&p.0), [Some(1), None]);
        z.uloz(&mut u).unwrap();
        assert_eq!(poradia(&p.0), [Some(1), Some(2)]);
        z.odober(0);
        z.uloz(&mut u).unwrap();
        assert_eq!(poradia(&p.0), [Some(3), Some(2)]);
        assert_eq!(Zbierka::nacitaj(&mut u).unwrap().len(), 1);
        // celá adresa s tokenom je len v súbore na karte, nie v Debug
        assert!(!format!("{u:?} {n:?}").contains(TAJNE));
        let _ = fs::remove_dir_all(&p.0);
    }

    #[test]
    fn atomovost_vypadok_a_chyba_zapisu() {
        let p = priecinok("atomovost");
        let mut u = SuborDoplnkov::nove(p.clone());
        let a = zbierka(&["a"]).zapis();
        let b = zbierka(&["a", "b"]).zapis();
        u.uloz(&a).unwrap();
        u.uloz(&b).unwrap();
        assert_eq!(u.nacitaj().unwrap().as_deref(), Some(b.as_str()));
        // výpadok počas zápisu: novší slot (2) neúplný → predošlá zbierka celá
        let s2 = cesta_slotu(&p.0, 2);
        let d = fs::read(&s2).unwrap();
        fs::write(&s2, &d[..d.len() / 2]).unwrap();
        assert_eq!(u.nacitaj().unwrap().as_deref(), Some(a.as_str()));
        // chyba zápisu (cieľ – poškodený slot 2 – sa nedá otvoriť): chyba, platná zbierka ostane
        fs::remove_file(&s2).unwrap();
        fs::create_dir(&s2).unwrap();
        assert!(u.uloz(&b).is_err());
        assert_eq!(u.nacitaj().unwrap().as_deref(), Some(a.as_str()));
        assert_eq!(poradia(&p.0)[0], Some(1), "platný slot sa neprepísal");
        fs::remove_dir(&s2).unwrap();
        // priveľká zbierka sa nezapíše vôbec
        let velka = format!("{a}#{}\n", "x".repeat(NAJVIAC_BAJTOV));
        let e = u.uloz(&velka).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(u.nacitaj().unwrap().as_deref(), Some(a.as_str()));
        // ďalší zápis po výpadku ide do poškodeného slotu, nie cez platný
        u.uloz(&b).unwrap();
        assert_eq!(poradia(&p.0), [Some(1), Some(2)]);
        assert_eq!(u.nacitaj().unwrap().as_deref(), Some(b.as_str()));
        let _ = fs::remove_dir_all(&p.0);
    }

    #[test]
    fn prava_0600() {
        let p = priecinok("prava");
        let mut u = SuborDoplnkov::nove(p.clone());
        u.uloz(&zbierka(&["a"]).zapis()).unwrap();
        let rezim = |c: &Path| fs::metadata(c).unwrap().permissions().mode() & 0o777;
        assert_eq!(rezim(&cesta_slotu(&p.0, 1)), 0o600);
        assert_eq!(rezim(&p.0), 0o700);
        // starší súbor s inými právami dostane pri zápise 0600
        fs::write(cesta_slotu(&p.0, 2), b"stary").unwrap();
        fs::set_permissions(cesta_slotu(&p.0, 2), fs::Permissions::from_mode(0o644)).unwrap();
        u.uloz(&zbierka(&["a", "b"]).zapis()).unwrap();
        assert_eq!(poradia(&p.0), [Some(1), Some(2)]);
        assert_eq!(rezim(&cesta_slotu(&p.0, 2)), 0o600);
        let _ = fs::remove_dir_all(&p.0);
    }

    #[test]
    fn poskodeny_zapis_bez_obsahu_v_chybe() {
        let p = priecinok("poskodeny");
        let mut u = SuborDoplnkov::nove(p.clone());
        fs::create_dir_all(&p.0).unwrap();
        // oba sloty poškodené (cudzí obsah s adresou) → chyba bez obsahu
        let zly = format!("LYRA-DOPLNKY 1\nD\t1\t{TAJNA}\t{{}}\n");
        fs::write(cesta_slotu(&p.0, 1), &zly).unwrap();
        fs::write(cesta_slotu(&p.0, 2), &zly[..20]).unwrap();
        let e = u.nacitaj().unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        let ez = Zbierka::nacitaj(&mut u).unwrap_err();
        for t in [e.to_string(), format!("{e:?}"), ez.to_string(), format!("{ez:?}")] {
            assert!(!t.contains(TAJNE) && !t.contains("LYRA-DOPLNKY"), "{t}");
        }
        // platný slot, ale poškodená zbierka (riadok s adresou) → chyba zbierky bez adresy
        fs::write(cesta_slotu(&p.0, 1), zakoduj_slot(1, zly.replace("D\t1", "D\tx").as_bytes())).unwrap();
        let ez = Zbierka::nacitaj(&mut u).unwrap_err();
        assert!(matches!(ez, Chyba::Zbierka(_)), "{ez}");
        assert!(!ez.to_string().contains(TAJNE), "{ez}");
        // platný slot, ale nie UTF-8
        fs::write(cesta_slotu(&p.0, 1), zakoduj_slot(2, b"LYRA-DOPLNKY 1\n\xff\xfe")).unwrap();
        let e = u.nacitaj().unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        // zápis po poškodení funguje (obrazovka C môže ponúknuť prázdnu zbierku)
        Zbierka::nova().uloz(&mut u).unwrap();
        assert!(Zbierka::nacitaj(&mut u).unwrap().is_empty());
        let _ = fs::remove_dir_all(&p.0);
    }

    // ------------------------------------------------------------------------------------- príkazový riadok

    /// Pevné odpovede (adresa, stav, telo) a adresy so zlyhaním siete.
    #[derive(Default)]
    struct Odpovede {
        pevne: Vec<(String, u16, String)>,
        zlyhania: Vec<String>,
    }

    /// Falošný prenos: pevné odpovede, adresy so zlyhaním siete; inak 404.
    #[derive(Clone, Default)]
    struct Falosny(Arc<Mutex<Odpovede>>);

    impl Falosny {
        fn odpovedz(&self, url: &str, stav: u16, telo: &str) {
            self.0.lock().unwrap().pevne.push((url.into(), stav, telo.into()));
        }

        fn zlyhaj(&self, url: &str) {
            self.0.lock().unwrap().zlyhania.push(url.into());
        }
    }

    impl Prenos for Falosny {
        fn posli(&mut self, url: &Url, _polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
            let u = url.to_string();
            let s = self.0.lock().unwrap();
            if s.zlyhania.contains(&u) {
                // chyba siete s celou adresou – klient ju nesmie vypísať
                return Err(Chyba::Siet { chyba: http::Chyba::ZlaAdresa(u), odoslane: false });
            }
            let (stav, telo) = s
                .pevne
                .iter()
                .find(|(a, ..)| *a == u)
                .map_or((404, String::new()), |(_, s, t)| (*s, t.clone()));
            Ok(Odpoved {
                hlavicka: Hlavicka { stav, dovod: String::new(), polia: Vec::new() },
                telo: Box::new(Cursor::new(telo.into_bytes())),
            })
        }
    }

    fn falosny() -> Falosny {
        let f = Falosny::default();
        f.odpovedz(TAJNA, 200, MANIFEST);
        f.odpovedz(
            &format!("{ZAKLAD}/catalog/movie/top.json"),
            200,
            r#"{"metas":[{"id":"tt1","type":"movie","name":"Prvý"},{"id":"tt2","type":"movie","name":"Druhý\nriadok"}]}"#,
        );
        f.odpovedz(&format!("{ZAKLAD}/catalog/series/nove.json"), 500, "");
        f.odpovedz(
            &format!("{ZAKLAD}/catalog/movie/top/search=matrix.json"),
            200,
            r#"{"metas":[{"id":"tt3","type":"movie","name":"Matrix"}]}"#,
        );
        f.odpovedz("https://chyba.example/tajny-token-123/manifest.json", 500, "");
        f.zlyhaj("https://siet.example/tajny-token-123/manifest.json");
        f
    }

    /// Spustí príkaz s falošným prenosom; (kód, výstup).
    fn spusti(p: Prikaz, u: &mut dyn UlozenieDoplnkov, f: &Falosny) -> (i32, String) {
        let mut von = Vec::new();
        let mut k = |_https: bool| Ok::<_, &'static str>(Klient::novy(Box::new(f.clone())));
        let kod = vykonaj(&p, u, &mut k, &mut von);
        (kod, String::from_utf8(von).unwrap())
    }

    #[test]
    fn prikazy_nikdy_nevypisu_celu_adresu() {
        let p = priecinok("prikazy");
        let mut u = SuborDoplnkov::nove(p.clone());
        let f = falosny();
        let mut vsetko = String::new();
        let mut krok = |prikaz: Prikaz, u: &mut dyn UlozenieDoplnkov, kod: i32, ma: &str| {
            let (k, t) = spusti(prikaz.clone(), u, &f);
            assert_eq!(k, kod, "{prikaz:?}: {t}");
            assert!(t.contains(ma), "{prikaz:?}: čakal som „{ma}“ v:\n{t}");
            vsetko += &t;
        };
        let oznacenie = AdresaDoplnku::rozober(TAJNA).unwrap().oznacenie();
        krok(Prikaz::Zoznam, &mut u, 0, "zbierka je prázdna");
        krok(Prikaz::Pridaj(Some(TAJNA.into())), &mut u, 0, &format!("pridaný 1. Filmy 1.0.0 · {oznacenie}"));
        krok(Prikaz::Pridaj(Some(format!(" {TAJNA}\n"))), &mut u, 1, "už je v zbierke");
        krok(
            Prikaz::Pridaj(Some(TAJNA.replace("https", "ftp"))),
            &mut u,
            1,
            "CHYBA doplnok: neplatná adresa",
        );
        krok(Prikaz::Pridaj(Some(TAJNA.replace(".json", ".txt"))), &mut u, 1, "manifest.json");
        krok(
            Prikaz::Pridaj(Some("https://chyba.example/tajny-token-123/manifest.json".into())),
            &mut u,
            1,
            "stavom 500",
        );
        krok(
            Prikaz::Pridaj(Some("https://siet.example/tajny-token-123/manifest.json".into())),
            &mut u,
            1,
            "CHYBA doplnok: sieť",
        );
        krok(Prikaz::Pridaj(Some("  ".into())), &mut u, 1, "adresa doplnku chýba");
        krok(Prikaz::Zoznam, &mut u, 0, &format!("1. Filmy 1.0.0 · {oznacenie} · zapnutý · katalógy 2"));
        krok(Prikaz::Katalogy, &mut u, 0, "1. Filmy · movie „Top“: 2 položky – Prvý, Druhý riadok");
        krok(Prikaz::Katalogy, &mut u, 0, "1. Filmy · series „Nové“: CHYBA doplnok odpovedal stavom 500");
        krok(Prikaz::Katalogy, &mut u, 0, "spolu: 2 položky, chýb 1");
        krok(Prikaz::Hladaj("matrix".into()), &mut u, 0, "1. Filmy · movie „Top“: 1 položka – Matrix");
        krok(Prikaz::Hladaj("matrix".into()), &mut u, 0, "doplnky 1 (zapnuté 1), katalógy 2");
        // zbierka na karte má celú adresu (aj token) – len tam
        assert!(u.nacitaj().unwrap().unwrap().contains(TAJNA));
        assert!(fs::read(cesta_slotu(&p.0, 1)).unwrap().windows(TAJNE.len()).any(|w| w == TAJNE.as_bytes()));
        krok(Prikaz::Odober(2), &mut u, 1, "doplnok č. 2 v zbierke nie je");
        krok(Prikaz::Odober(1), &mut u, 0, &format!("odobraný 1. Filmy · {oznacenie}"));
        krok(Prikaz::Zoznam, &mut u, 0, "doplnky 0 (zapnuté 0), katalógy 0");
        // poškodená karta: chyba bez obsahu
        fs::write(cesta_slotu(&p.0, 1), TAJNA).unwrap();
        fs::write(cesta_slotu(&p.0, 2), TAJNA).unwrap();
        krok(Prikaz::Zoznam, &mut u, 1, "CHYBA zbierka doplnkov sa nedá načítať");
        assert!(!vsetko.contains(TAJNE), "výstup prezradil adresu:\n{vsetko}");
        assert!(vsetko.lines().all(|r| r.starts_with("DOPLNKY ")), "{vsetko}");
        let _ = fs::remove_dir_all(&p.0);
    }

    #[test]
    fn bez_casu_zo_siete_nic_neodide() {
        let preloz =
            || -> lyra_doplnky::klient::Prekladac { Box::new(|_| Err(http::Chyba::PrilisVelaPresmerovani)) };
        assert_eq!(klient_s_casom(None, true, preloz()).err(), Some(BEZ_CASU));
        assert!(klient_s_casom(None, false, preloz()).is_ok(), "http:// (domáca sieť) bez času");
        assert!(klient_s_casom(Some(1_796_000_000), true, preloz()).is_ok());
        let p = priecinok("bez-casu");
        let mut u = SuborDoplnkov::nove(p.clone());
        let mut von = Vec::new();
        let mut k = |https: bool| klient_s_casom(None, https, preloz());
        assert_eq!(vykonaj(&Prikaz::Pridaj(Some(TAJNA.into())), &mut u, &mut k, &mut von), 1);
        let t = String::from_utf8(von).unwrap();
        assert_eq!(t, "DOPLNKY CHYBA čas zo siete ešte nie je\n");
        assert!(Zbierka::nacitaj(&mut u).unwrap().is_empty());
        let _ = fs::remove_dir_all(&p.0);
    }

    #[test]
    fn argumenty_prikazu() {
        let a = |t: &str| -> Vec<String> { t.split(' ').map(String::from).collect() };
        let r = |t: &str| rozober_argumenty(&a(t));
        assert_eq!(r("klic --doplnky zoznam"), Ok((Prikaz::Zoznam, Miesto::Karta)));
        assert_eq!(r("klic --doplnky katalógy"), Ok((Prikaz::Katalogy, Miesto::Karta)));
        assert_eq!(r("klic --doplnky pridaj"), Ok((Prikaz::Pridaj(None), Miesto::Karta)));
        assert_eq!(r("klic --doplnky pridaj -"), Ok((Prikaz::Pridaj(None), Miesto::Karta)));
        assert_eq!(
            r(&format!("klic --doplnky pridaj {TAJNA} --priecinok /tmp/d")),
            Ok((Prikaz::Pridaj(Some(TAJNA.into())), Miesto::Priecinok("/tmp/d".into())))
        );
        assert_eq!(
            r("klic --doplnky --oddiel /dev/sda2 odober 3"),
            Ok((Prikaz::Odober(3), Miesto::Oddiel("/dev/sda2".into())))
        );
        assert_eq!(
            r("klic --doplnky hladaj hra o tróny"),
            Ok((Prikaz::Hladaj("hra o tróny".into()), Miesto::Karta))
        );
        for zle in [
            "klic --doplnky",
            "klic --doplnky odober 0",
            "klic --doplnky odober x",
            "klic --doplnky hladaj",
            "klic --doplnky zoznam navyse",
            "klic --doplnky --priecinok",
        ] {
            assert!(r(zle).is_err(), "{zle}");
        }
        // chyby neopakujú argumenty (adresa bez „pridaj“, priveľa adries)
        for zle in [format!("klic --doplnky {TAJNA}"), format!("klic --doplnky pridaj {TAJNA} {TAJNA}")] {
            let e = r(&zle).unwrap_err();
            assert!(!e.contains(TAJNE), "{e}");
        }
        assert!(!format!("{:?}", Prikaz::Pridaj(Some(TAJNA.into()))).contains(TAJNE));
    }

    #[test]
    fn servery_dns_z_resolv_conf() {
        let t = "# KLÍČ\nnameserver 192.168.1.1\nnameserver  2001:db8::1 # druhý\n;nameserver 9.9.9.9\n\
                 nameserverX 1.1.1.1\nnameserver 0.0.0.0\noptions timeout:2\nnameserver zle\n";
        assert_eq!(
            servery_dns(t),
            ["192.168.1.1".parse::<IpAddr>().unwrap(), "2001:db8::1".parse().unwrap()]
        );
        assert!(servery_dns("").is_empty());
    }

    #[test]
    fn texty_od_doplnku_na_vystup() {
        assert_eq!(cisty("Filmy\n\x1b[31mčervené", 60), "Filmy  [31mčervené");
        assert_eq!(cisty("abcdef", 3), "abc…");
        assert_eq!(poloziek(0), "0 položiek");
        assert_eq!(poloziek(1), "1 položka");
        assert_eq!(poloziek(4), "4 položky");
        assert_eq!(poloziek(5), "5 položiek");
    }
}

//! H37 (vlákno A, 6. 12. 2026): dlaždica aplikácie hybridného obrazu na domovskej obrazovke TV (Domov) – súkromný
//! doplnok vlastníka (S2) s **vlastným menom a originálnou ikonou** (rozhodnutie vlastníka 6. 12. 10:49). Meno
//! a ikona sa berú **len z balíka na karte** (`HYBRID/doplnky/*.deb`):
//!
//! - súbor `.desktop` (Desktop Entry Specification 1.5): skupina `[Desktop Entry]` s `Type=Application`, `Exec`
//!   a bez `NoDisplay`/`Hidden` (ako R421); meno z `Name[jazyk_KRAJINA]`, `Name[jazyk]`, potom `Name` (pravidlo
//!   špecifikácie pre LC_MESSAGES), ikona z `Icon`;
//! - ikona podľa Icon Theme Specification 0.13: téma hicolor `usr/share/icons/hicolor/<Š>x<V>[@<mierka>]/apps/
//!   <meno>.png` – najväčšia dostupná, potom `usr/share/pixmaps/<meno>.png`, pri absolútnej ceste v `Icon` tá
//!   (len PNG – vlastný vykresľovač SVG nemáme, téma `scalable` sa preskočí).
//!
//! **Vyrovnávacia pamäť na karte** `HYBRID/aplikacia/` (`meno.txt` s kľúčom balíka R419 a menami, `ikona.png`):
//! zapíše ju pomocník hybridu hneď po rozbalení doplnkov (R416/R419, [`uloz_po_rozbaleni`]) a Domov ju pri štarte
//! len prečíta ([`pre_domov`]) – bez čakania. Keď pamäť ešte nie je (balík sa nikdy nerozbalil), Domov vo vlákne
//! prečíta `.desktop` a ikonu priamo z `.deb` vlastným kódom (ar, tar POSIX/GNU/pax, gzip/DEFLATE z
//! `orchidea-formaty`) a pamäť zapíše sám. Kompresiu xz a zstd projekt nemá (vlastný dekompresor sa kvôli tomu
//! nerobí) – vtedy dlaždica ukáže všeobecné meno a ikonu až do prvého spustenia aplikácie.
//!
//! Dlaždica je len vtedy, keď je na karte hybridný obraz (`HYBRID/debian13-arm64.sqfs`) aj balík s aplikáciou.
//! Kreslí ju Domov **rovnakým mechanizmom ako vlastnú dlaždicu servera médií** (C `Domov::nastav_dlazdicu` – meno
//! a bajty PNG; dekódovanie, zmenšenie a priehľadná ikona s alfou na podklade dlaždice robí Domov).
//!
//! **H162:** meno a ikona zo zberača (`_domov/S2` v priečinku meraní na PC – `domov_zberaca.rs`) majú prednosť po
//! poliach pred balíkom; dlaždica sa však ukáže len s hybridným obrazom a balíkom na karte ako doteraz.
//!
//! **Súkromie:** meno, ikona, meno balíka ani cesty nejdú do záznamu, zberaču ani na GitHub – riadky záznamu
//! hovoria len „meno a ikona aplikácie z balíka – áno/nie, ikona Š×V“.

use crate::hybrid::{DOPLNKY_NA_NOSICI, OBRAZ_NA_NOSICI, SUBOR_HYBRID};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Vyrovnávacia pamäť mena a ikony na nosiči hybridu (vedľa `HYBRID/doplnky`).
pub const PAMAT_NA_NOSICI: &str = "HYBRID/aplikacia";
const SUBOR_MENO: &str = "meno.txt";
const SUBOR_IKONA: &str = "ikona.png";
/// Najväčší súbor ikony (PNG) a súboru `.desktop`, ktorý sa prečíta.
const NAJVIAC_SUBOR: u64 = 4 << 20;
/// Pri čítaní z `.deb`: spolu najviac toľko zaujímavých súborov v pamäti.
const NAJVIAC_SPOLU: usize = 32 << 20;
/// Pri čítaní z `.deb`: ostatné PNG (cieľ odkazu ikony, `Icon=` s absolútnou cestou) spolu najviac toľko.
const NAJVIAC_INE_PNG: usize = 16 << 20;
/// Zbalený `data.tar.gz` sa číta celý do pamäte – väčší sa nečíta (RPi 3 B+ má 1 GB).
const NAJVIAC_GZIP: u64 = 384 << 20;

// ---------------------------------------------------------------------------------------------------------------
// Súbor .desktop a výber ikony
// ---------------------------------------------------------------------------------------------------------------

/// Meno a ikona zo súboru `.desktop`. `mena` = (miestne nastavenie z `Name[…]`, prázdne pre `Name`; hodnota).
/// Súkromné – nikdy do záznamu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Desktop {
    pub mena: Vec<(String, String)>,
    pub ikona: Option<String>,
}

/// Všeobecné úniky hodnoty typu reťazec (`\s`, `\n`, `\t`, `\r`, `\\`) – Desktop Entry Specification, 4.
fn odescapuj(h: &str) -> String {
    let mut o = String::new();
    let mut z = h.chars();
    while let Some(c) = z.next() {
        if c != '\\' {
            o.push(c);
            continue;
        }
        match z.next() {
            Some('s') => o.push(' '),
            Some('n') => o.push('\n'),
            Some('t') => o.push('\t'),
            Some('r') => o.push('\r'),
            Some('\\') => o.push('\\'),
            Some(d) => {
                o.push('\\');
                o.push(d);
            }
            None => o.push('\\'),
        }
    }
    o
}

/// Meno na dlaždicu: bez riadiacich znakov a nových riadkov, najviac 80 znakov.
fn ciste_meno(t: &str) -> String {
    let t: String = t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
}

/// `[Desktop Entry]` aplikácie → mená a ikona; `None`, ak to nie je spustiteľná aplikácia (R421: `Type=Application`,
/// `Exec`, nie `NoDisplay`/`Hidden`).
pub fn citaj_desktop(text: &str) -> Option<Desktop> {
    crate::hybrid::exec_z_desktop(text)?;
    let mut d = Desktop::default();
    let mut v_skupine = false;
    for r in text.lines() {
        let r = r.trim();
        if r.starts_with('[') {
            v_skupine = r == "[Desktop Entry]";
            continue;
        }
        let Some((k, h)) = r.split_once('=').filter(|_| v_skupine) else { continue };
        let (k, h) = (k.trim(), odescapuj(h.trim()));
        if k == "Icon" {
            d.ikona = Some(h.trim().to_string()).filter(|i| !i.is_empty() && !i.contains('\n'));
            continue;
        }
        let h = ciste_meno(&h);
        if h.is_empty() {
            continue;
        }
        if k == "Name" {
            d.mena.push((String::new(), h));
        } else if let Some(m) = k.strip_prefix("Name[").and_then(|m| m.strip_suffix(']')) {
            d.mena.push((m.to_string(), h));
        }
    }
    Some(d)
}

/// Miestne nastavenie hybridu pre jazyk Domova (`cs`, `sk`, `en`) – obraz má len tieto tri (`zostav.sh`).
pub fn locale_jazyka(jazyk: &str) -> &'static str {
    match jazyk {
        "sk" => "sk_SK",
        "en" => "en_GB",
        _ => "cs_CZ",
    }
}

/// Meno pre jazyk Domova: `Name[jazyk_KRAJINA]`, `Name[jazyk]`, potom `Name` (Desktop Entry Specification 5 –
/// modifikátor `@…` a kódovanie `.…` sa pri porovnaní vynechajú).
pub fn meno_pre_jazyk(mena: &[(String, String)], jazyk: &str) -> Option<String> {
    let loc = locale_jazyka(jazyk);
    let bez = |m: &str| m.split(['.', '@']).next().unwrap_or("").to_string();
    [loc, &loc[..2], ""]
        .iter()
        .find_map(|hladane| mena.iter().find(|(m, _)| bez(m) == *hladane).map(|(_, h)| h.clone()))
}

/// Veľkosť ikony z mena priečinka témy (`512x512` → 512, `256x256@2` → 512); `scalable` a iné → `None`.
fn velkost_priecinka(m: &str) -> Option<u32> {
    let (rozmer, mierka) = m.split_once('@').unwrap_or((m, "1"));
    let (s, v) = rozmer.split_once('x')?;
    let (s, v, k) = (s.parse::<u32>().ok()?, v.parse::<u32>().ok()?, mierka.parse::<u32>().ok()?);
    (s == v && (1..=8).contains(&k)).then_some(s * k)
}

/// Najlepšia ikona `ikona` (hodnota `Icon=`) medzi cestami súborov balíka (relatívne ku koreňu, bez `/` a `./`) →
/// (cesta, veľkosť; 0 = neznáma). Téma hicolor s najväčšou veľkosťou, potom pixmaps, pri absolútnej ceste tá.
pub fn vyber_ikonu<'a>(subory: impl IntoIterator<Item = &'a str>, ikona: &str) -> Option<(String, u32)> {
    let subory: Vec<&str> = subory.into_iter().collect();
    if ikona.starts_with('/') {
        let c = ikona.trim_start_matches('/');
        return (c.to_ascii_lowercase().ends_with(".png") && subory.contains(&c)).then(|| (c.to_string(), 0));
    }
    if ikona.contains('/') || ikona.is_empty() {
        return None;
    }
    // Icon Theme Specification: meno bez prípony; niektoré balíky ju píšu aj tak
    let meno = ikona.strip_suffix(".png").unwrap_or(ikona);
    let subor = format!("{meno}.png");
    let hicolor = subory
        .iter()
        .filter_map(|c| {
            let z = c.strip_prefix("usr/share/icons/hicolor/")?;
            let (priecinok, zvysok) = z.split_once('/')?;
            (zvysok.strip_prefix("apps/")? == subor).then_some((c.to_string(), velkost_priecinka(priecinok)?))
        })
        .max_by_key(|(_, v)| *v);
    hicolor.or_else(|| {
        let p = format!("usr/share/pixmaps/{subor}");
        subory.contains(&p.as_str()).then_some((p, 0))
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Vyrovnávacia pamäť na karte (HYBRID/aplikacia)
// ---------------------------------------------------------------------------------------------------------------

/// Obsah vyrovnávacej pamäte: kľúč balíka (R419 – z mena, veľkosti a času balíka; meno sa nepíše), mená a PNG ikony.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pamat {
    pub kluc: String,
    pub mena: Vec<(String, String)>,
    pub ikona: Option<Vec<u8>>,
}

/// Zapíše pamäť do `priecinok`: najprv ikonu (alebo zmaže starú), `meno.txt` s kľúčom posledný – nedokončený zápis
/// tak nikdy nevyzerá ako platná pamäť iného balíka.
pub fn zapis_pamat(priecinok: &Path, p: &Pamat) -> io::Result<()> {
    fs::create_dir_all(priecinok)?;
    let _ = fs::remove_file(priecinok.join(SUBOR_MENO));
    match &p.ikona {
        Some(png) => fs::write(priecinok.join(SUBOR_IKONA), png)?,
        None => {
            let _ = fs::remove_file(priecinok.join(SUBOR_IKONA));
        }
    }
    let mut t = String::from(
        "# ORCHIDEA (H37): meno aplikácie z balíka pre dlaždicu Domova – súkromné, vytvára sa samo\r\n",
    );
    t.push_str(&format!("kluc={}\r\n", p.kluc));
    for (m, h) in &p.mena {
        let k = if m.is_empty() { "Name".to_string() } else { format!("Name[{m}]") };
        t.push_str(&format!("{k}={}\r\n", ciste_meno(h)));
    }
    let mut f = File::create(priecinok.join(SUBOR_MENO))?;
    f.write_all(t.as_bytes())?;
    f.sync_all()
}

/// Prečíta pamäť; `None`, ak nie je alebo nemá kľúč.
pub fn citaj_pamat(priecinok: &Path) -> Option<Pamat> {
    let t = fs::read_to_string(priecinok.join(SUBOR_MENO)).ok()?;
    let mut p = Pamat::default();
    for r in t.lines() {
        let Some((k, h)) = r.trim().split_once('=') else { continue };
        if k == "kluc" {
            p.kluc = h.to_string();
        } else if k == "Name" {
            p.mena.push((String::new(), h.to_string()));
        } else if let Some(m) = k.strip_prefix("Name[").and_then(|m| m.strip_suffix(']')) {
            p.mena.push((m.to_string(), h.to_string()));
        }
    }
    let ikona = priecinok.join(SUBOR_IKONA);
    p.ikona =
        fs::metadata(&ikona).ok().filter(|m| m.len() <= NAJVIAC_SUBOR).and_then(|_| fs::read(&ikona).ok());
    (!p.kluc.is_empty()).then_some(p)
}

// ---------------------------------------------------------------------------------------------------------------
// Rozbalená vrstva doplnku (pomocník hybridu po R416/R419)
// ---------------------------------------------------------------------------------------------------------------

/// Súbor `rel` vo vrstve – symbolické odkazy sa rozvinú vo vrstve (absolútny cieľ = od koreňa vrstvy, nie hostiteľa);
/// výsledok musí ostať vo vrstve. Najviac 4 MiB.
fn citaj_vo_vrstve(vrstva: &Path, rel: &str) -> Option<Vec<u8>> {
    let mut p = vrstva.join(rel);
    for _ in 0..8 {
        let m = fs::symlink_metadata(&p).ok()?;
        if !m.file_type().is_symlink() {
            break;
        }
        let ciel = fs::read_link(&p).ok()?;
        p = match ciel.strip_prefix("/") {
            Ok(r) => vrstva.join(r),
            Err(_) => p.parent()?.join(ciel),
        };
    }
    let (koren, skutocna) = (fs::canonicalize(vrstva).ok()?, fs::canonicalize(&p).ok()?);
    let m = fs::metadata(&skutocna).ok()?;
    (skutocna.starts_with(&koren) && m.is_file() && m.len() <= NAJVIAC_SUBOR)
        .then(|| fs::read(&skutocna).ok())?
}

/// Cesty ikon vo vrstve (relatívne): `usr/share/icons/hicolor/*/apps/*.png` a `usr/share/pixmaps/*.png`.
fn ikony_vo_vrstve(vrstva: &Path) -> Vec<String> {
    let mena = |rel: &str| -> Vec<String> {
        fs::read_dir(vrstva.join(rel))
            .map(|d| d.flatten().filter_map(|e| e.file_name().to_str().map(str::to_string)).collect())
            .unwrap_or_default()
    };
    let mut v: Vec<String> = Vec::new();
    for t in mena("usr/share/icons/hicolor") {
        let rel = format!("usr/share/icons/hicolor/{t}/apps");
        v.extend(mena(&rel).into_iter().filter(|m| m.ends_with(".png")).map(|m| format!("{rel}/{m}")));
    }
    v.extend(
        mena("usr/share/pixmaps")
            .into_iter()
            .filter(|m| m.ends_with(".png"))
            .map(|m| format!("usr/share/pixmaps/{m}")),
    );
    v
}

/// Z rozbalenej vrstvy doplnku: prvý `.desktop` aplikácie (podľa mena súboru) a PNG jeho ikony.
pub fn z_vrstvy(vrstva: &Path) -> Option<(Desktop, Option<Vec<u8>>)> {
    let mut subory: Vec<PathBuf> = fs::read_dir(vrstva.join("usr/share/applications"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "desktop"))
        .collect();
    subory.sort();
    let d = subory.iter().find_map(|f| {
        let rel = f.strip_prefix(vrstva).ok()?.to_str()?.to_string();
        citaj_desktop(&String::from_utf8_lossy(&citaj_vo_vrstve(vrstva, &rel)?))
    })?;
    let mut kandidati = ikony_vo_vrstve(vrstva);
    if let Some(a) = d.ikona.as_deref().filter(|i| i.starts_with('/')) {
        kandidati.push(a.trim_start_matches('/').to_string());
    }
    let ikona = d
        .ikona
        .as_deref()
        .and_then(|i| vyber_ikonu(kandidati.iter().map(String::as_str), i))
        .and_then(|(c, _)| citaj_vo_vrstve(vrstva, &c))
        .filter(|png| png.starts_with(&orchidea_formaty::png::PODPIS));
    Some((d, ikona))
}

/// Balíky v priečinku doplnkov podľa `doplnok=` z HYBRID.TXT (časť mena, bez ohľadu na veľké písmená – R421).
fn vybrane_balicky(doplnky: &Path, vyber: Option<&str>) -> Vec<(String, PathBuf)> {
    crate::hybrid::doplnky_v_priecinku(doplnky)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, b)| {
            vyber.is_none_or(|v| {
                b.file_name().is_some_and(|m| m.to_string_lossy().to_lowercase().contains(&v.to_lowercase()))
            })
        })
        .collect()
}

/// Riadok záznamu o mene a ikone – bez mena, len áno/nie a rozmer ikony (rozhodnutie vlastníka 6. 12.).
fn riadok_zaznamu(odkial: &str, ikona: Option<&[u8]>) -> String {
    let rozmer = ikona
        .and_then(|png| orchidea_formaty::png::citaj_hlavicku(png).ok())
        .map_or("ikona nie".to_string(), |h| format!("ikona {}×{}", h.sirka, h.vyska));
    format!("meno a ikona aplikácie z balíka ({odkial}) – áno, {rozmer}")
}

/// Pomocník hybridu po rozbalení doplnkov (R416/R419): meno a ikona aplikácie z vrstvy `doplnky/<kľúč>` dátového
/// obrazu `data` do vyrovnávacej pamäte vedľa priečinka doplnkov na nosiči (`HYBRID/aplikacia/`). Len pre priečinok
/// `…/HYBRID/doplnky` (nie pre skúšobné priečinky `klic --hybrid --doplnky` v CI). Vráti riadok záznamu.
pub fn uloz_po_rozbaleni(doplnky: &Path, data: &str, vyber: Option<&str>) -> Option<String> {
    if !doplnky.ends_with(DOPLNKY_NA_NOSICI) {
        return None;
    }
    let pamat = doplnky.parent()?.join("aplikacia");
    for (k, _) in vybrane_balicky(doplnky, vyber) {
        let Some((d, ikona)) = z_vrstvy(&Path::new(data).join("doplnky").join(&k)) else { continue };
        let riadok = riadok_zaznamu("po rozbalení", ikona.as_deref());
        let p = Pamat { kluc: k, mena: d.mena, ikona };
        // pri každom štarte hybridu – zapisuje sa len zmena (karta)
        if citaj_pamat(&pamat).as_ref() == Some(&p) {
            return Some(format!("dlaždica Domova: {riadok}, {PAMAT_NA_NOSICI}/ bez zmeny (H37)"));
        }
        return Some(match zapis_pamat(&pamat, &p) {
            Ok(()) => format!("dlaždica Domova: {riadok}, uložené do {PAMAT_NA_NOSICI}/ (H37)"),
            Err(e) => format!("dlaždica Domova: vyrovnávacia pamäť sa nezapísala ({e})"),
        });
    }
    Some("dlaždica Domova: meno a ikona aplikácie z balíka – nie (v doplnku nie je súbor .desktop)".into())
}

// ---------------------------------------------------------------------------------------------------------------
// Balík .deb vlastným kódom: ar (deb(5)), tar (POSIX.1-2001 ustar, GNU, pax), gzip/DEFLATE (orchidea-formaty)
// ---------------------------------------------------------------------------------------------------------------

/// Zaujímavý súbor v balíku: `.desktop` v `usr/share/applications`, PNG v téme hicolor a v pixmaps.
fn zaujimavy(c: &str) -> bool {
    let png = c.to_ascii_lowercase().ends_with(".png");
    if let Some(m) = c.strip_prefix("usr/share/applications/") {
        return !m.contains('/') && m.ends_with(".desktop");
    }
    if let Some(m) = c.strip_prefix("usr/share/pixmaps/") {
        return !m.contains('/') && png;
    }
    c.strip_prefix("usr/share/icons/hicolor/")
        .and_then(|z| z.split_once('/'))
        .is_some_and(|(_, z)| z.strip_prefix("apps/").is_some_and(|m| !m.contains('/')) && png)
}

/// Cesta v archíve bez `./` a `/` na začiatku; `..` sa nepripúšťa.
fn normalizuj(c: &str) -> Option<String> {
    let mut casti = Vec::new();
    for k in Path::new(c).components() {
        match k {
            Component::Normal(x) => casti.push(x.to_str()?.to_string()),
            Component::CurDir | Component::RootDir => {}
            _ => return None,
        }
    }
    (!casti.is_empty()).then(|| casti.join("/"))
}

/// Číslo z hlavičky tar: osmičkové ASCII (medzery a nuly na konci), alebo binárne (GNU – najvyšší bit prvého bajtu).
fn cislo_tar(b: &[u8]) -> Option<u64> {
    if b.first().is_some_and(|x| x & 0x80 != 0) {
        return Some(b[1..].iter().fold(0u64, |a, &x| (a << 8) | u64::from(x)));
    }
    let t = std::str::from_utf8(b).ok()?.trim_matches(|c: char| c == '\0' || c == ' ');
    if t.is_empty() { Some(0) } else { u64::from_str_radix(t, 8).ok() }
}

fn text_tar(b: &[u8]) -> String {
    let n = b.iter().position(|&x| x == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..n]).into_owned()
}

/// Kam idú údaje práve čítaného záznamu tar.
enum CielTar {
    Preskoc,
    Uloz(String, Vec<u8>),
    DlheMeno(Vec<u8>),
    Pax(Vec<u8>),
}

/// Čítač tar po kúskoch (výstup gzip prichádza po ≈ 256 KiB): zo zaujímavých súborov (`zaujimavy`) a z ostatných PNG
/// (do 16 MiB spolu) si nechá obsah, z ostatných nič; symbolické a pevné odkazy si zapamätá (ikona býva odkaz).
#[derive(Default)]
struct CitacTar {
    buf: Vec<u8>,
    /// (zvyšok údajov záznamu, výplň do 512, cieľ)
    zaznam: Option<(u64, u64, CielTar)>,
    dlhe_meno: Option<String>,
    subory: Vec<(String, Vec<u8>)>,
    odkazy: Vec<(String, String)>,
    spolu: usize,
    spolu_ine: usize,
    koniec: bool,
}

impl CitacTar {
    fn pridaj(&mut self, kus: &[u8]) -> io::Result<()> {
        if self.koniec {
            return Ok(());
        }
        self.buf.extend_from_slice(kus);
        let mut i = 0;
        loop {
            if let Some((zvysok, vypln, ciel)) = self.zaznam.as_mut() {
                let n = (*zvysok).min((self.buf.len() - i) as u64) as usize;
                match ciel {
                    CielTar::Uloz(_, v) | CielTar::DlheMeno(v) | CielTar::Pax(v) => {
                        v.extend_from_slice(&self.buf[i..i + n])
                    }
                    CielTar::Preskoc => {}
                }
                i += n;
                *zvysok -= n as u64;
                let m = (*vypln).min((self.buf.len() - i) as u64) as usize;
                i += m;
                *vypln -= m as u64;
                if *zvysok > 0 || *vypln > 0 {
                    break;
                }
                if let Some((_, _, ciel)) = self.zaznam.take() {
                    self.dokonci(ciel);
                }
                continue;
            }
            if self.buf.len() - i < 512 {
                break;
            }
            let h: [u8; 512] = self.buf[i..i + 512].try_into().map_err(|_| io::Error::other("tar"))?;
            i += 512;
            if h.iter().all(|&b| b == 0) {
                // koniec archívu (dva nulové bloky) – ďalej nič
                self.koniec = true;
                break;
            }
            self.hlavicka(&h)?;
        }
        self.buf.drain(..i.min(self.buf.len()));
        Ok(())
    }

    fn hlavicka(&mut self, h: &[u8; 512]) -> io::Result<()> {
        let sucet = cislo_tar(&h[148..156]).ok_or_else(|| io::Error::other("tar: zlý kontrolný súčet"))?;
        let spocitany: u64 =
            h.iter().enumerate().map(|(j, &b)| if (148..156).contains(&j) { 32 } else { u64::from(b) }).sum();
        if sucet != spocitany {
            return Err(io::Error::other("tar: kontrolný súčet hlavičky nesedí"));
        }
        let velkost = cislo_tar(&h[124..136]).ok_or_else(|| io::Error::other("tar: zlá veľkosť"))?;
        let typ = h[156];
        let meno = match self.dlhe_meno.take() {
            Some(m) => m,
            None => {
                let (meno, predpona) = (text_tar(&h[..100]), text_tar(&h[345..500]));
                if &h[257..262] == b"ustar" && !predpona.is_empty() {
                    format!("{predpona}/{meno}")
                } else {
                    meno
                }
            }
        };
        let cesta = normalizuj(&meno);
        let ciel = match typ {
            b'0' | 0 | b'7' => match cesta {
                Some(c)
                    if zaujimavy(&c)
                        && velkost <= NAJVIAC_SUBOR
                        && self.spolu + velkost as usize <= NAJVIAC_SPOLU =>
                {
                    self.spolu += velkost as usize;
                    CielTar::Uloz(c, Vec::with_capacity(velkost as usize))
                }
                // ostatné PNG – ikona býva odkaz do priečinka aplikácie (`/opt/…`) alebo absolútna cesta v `Icon=`
                Some(c)
                    if c.to_ascii_lowercase().ends_with(".png")
                        && velkost <= NAJVIAC_SUBOR
                        && self.spolu_ine + velkost as usize <= NAJVIAC_INE_PNG =>
                {
                    self.spolu_ine += velkost as usize;
                    CielTar::Uloz(c, Vec::with_capacity(velkost as usize))
                }
                _ => CielTar::Preskoc,
            },
            b'1' | b'2' => {
                if let Some(c) = cesta.filter(|c| zaujimavy(c)) {
                    self.odkazy.push((c, text_tar(&h[157..257])));
                }
                CielTar::Preskoc
            }
            b'L' if velkost <= 64 * 1024 => CielTar::DlheMeno(Vec::new()),
            b'x' if velkost <= 1 << 20 => CielTar::Pax(Vec::new()),
            _ => CielTar::Preskoc,
        };
        self.zaznam = Some((velkost, velkost.next_multiple_of(512) - velkost, ciel));
        Ok(())
    }

    fn dokonci(&mut self, ciel: CielTar) {
        match ciel {
            CielTar::Uloz(c, v) => self.subory.push((c, v)),
            CielTar::DlheMeno(v) => self.dlhe_meno = Some(text_tar(&v)),
            CielTar::Pax(v) => self.dlhe_meno = pax_cesta(&v),
            CielTar::Preskoc => {}
        }
    }

    /// Obsah súboru `c` – aj cez odkazy (relatívne k priečinku odkazu alebo od koreňa balíka).
    fn obsah(&self, c: &str) -> Option<&[u8]> {
        let mut c = c.to_string();
        for _ in 0..8 {
            if let Some((_, v)) = self.subory.iter().find(|(m, _)| *m == c) {
                return Some(v);
            }
            let (_, ciel) = self.odkazy.iter().find(|(m, _)| *m == c)?;
            c = if ciel.starts_with('/') {
                normalizuj(ciel)?
            } else {
                let rodic =
                    Path::new(&c).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                rozvin(&format!("{rodic}/{ciel}"))?
            };
        }
        None
    }
}

/// Relatívna cesta s `..` (cieľ odkazu) → cesta od koreňa balíka.
fn rozvin(c: &str) -> Option<String> {
    let mut casti: Vec<&str> = Vec::new();
    for k in c.split('/') {
        match k {
            "" | "." => {}
            ".." => {
                casti.pop()?;
            }
            x => casti.push(x),
        }
    }
    Some(casti.join("/"))
}

/// Záznam pax (POSIX.1-2001, `x`): riadky „dĺžka kľúč=hodnota\n“ → hodnota `path`.
fn pax_cesta(v: &[u8]) -> Option<String> {
    let mut i = 0;
    let mut cesta = None;
    while i < v.len() {
        let medzera = v[i..].iter().position(|&b| b == b' ')? + i;
        let dlzka: usize = std::str::from_utf8(&v[i..medzera]).ok()?.parse().ok()?;
        let zaznam = v.get(medzera + 1..i + dlzka)?;
        let t = String::from_utf8_lossy(zaznam);
        if let Some(c) = t.trim_end_matches('\n').strip_prefix("path=") {
            cesta = Some(c.to_string());
        }
        i += dlzka.max(1);
    }
    cesta
}

/// Výsledok čítania balíka: `.desktop` aplikácie a PNG ikony; `None` = balík nemá aplikáciu.
pub type ZBalika = Option<(Desktop, Option<Vec<u8>>)>;

/// Meno a ikona priamo z balíka `.deb` (deb(5): archív ar s `debian-binary`, `control.tar.*`, `data.tar.*`).
/// `data.tar` nezbalený alebo gzip; xz, zstd a bzip2 → chyba (vlastný dekompresor nemáme). `zrusit` zastaví
/// rozbaľovanie (koniec Domova).
pub fn z_balika_deb(subor: &Path, zrusit: &AtomicBool) -> Result<ZBalika, String> {
    let mut f = File::open(subor).map_err(|e| format!("balík: {e}"))?;
    let mut magia = [0u8; 8];
    f.read_exact(&mut magia).map_err(|e| format!("balík: {e}"))?;
    if &magia != b"!<arch>\n" {
        return Err("balík nie je archív ar (.deb)".into());
    }
    loop {
        let mut h = [0u8; 60];
        if f.read_exact(&mut h).is_err() {
            return Err("v balíku nie je data.tar".into());
        }
        if &h[58..60] != b"`\n" {
            return Err("poškodená hlavička archívu ar".into());
        }
        let meno = String::from_utf8_lossy(&h[..16]).trim_end().trim_end_matches('/').to_string();
        let velkost: u64 = String::from_utf8_lossy(&h[48..58])
            .trim()
            .parse()
            .map_err(|_| "zlá veľkosť člena archívu ar".to_string())?;
        if let Some(kompresia) = meno.strip_prefix("data.tar") {
            let mut tar = CitacTar::default();
            match kompresia {
                "" => {
                    let mut zvysok = velkost;
                    let mut kus = vec![0u8; 256 * 1024];
                    while zvysok > 0 && !tar.koniec {
                        if zrusit.load(Ordering::Relaxed) {
                            return Err("zrušené".into());
                        }
                        let n = zvysok.min(kus.len() as u64) as usize;
                        f.read_exact(&mut kus[..n]).map_err(|e| format!("balík: {e}"))?;
                        tar.pridaj(&kus[..n]).map_err(|e| e.to_string())?;
                        zvysok -= n as u64;
                    }
                }
                ".gz" if velkost <= NAJVIAC_GZIP => {
                    let mut data = vec![0u8; velkost as usize];
                    f.read_exact(&mut data).map_err(|e| format!("balík: {e}"))?;
                    let limit = usize::try_from(8u64 << 30).unwrap_or(usize::MAX / 2);
                    let v = orchidea_formaty::deflate::gzip_rozbal_prudom(&data, limit, &mut |kus| {
                        if zrusit.load(Ordering::Relaxed) {
                            return Err(io::Error::other("zrušené").into());
                        }
                        if tar.koniec {
                            // všetko potrebné je prečítané – zvyšok (výplň za archívom) netreba
                            return Ok(());
                        }
                        tar.pridaj(kus).map_err(Into::into)
                    });
                    v.map_err(|e| format!("data.tar.gz: {e}"))?;
                }
                ".gz" => return Err(format!("data.tar.gz má {} MiB – väčší sa nečíta", velkost >> 20)),
                k => {
                    return Err(format!(
                        "data.tar{k} – vlastný dekompresor xz/zstd nemáme, meno a ikona až po prvom spustení"
                    ));
                }
            }
            return Ok(vyber_z_taru(&tar));
        }
        f.seek(SeekFrom::Current((velkost + velkost % 2) as i64)).map_err(|e| format!("balík: {e}"))?;
    }
}

/// Prvý `.desktop` aplikácie (podľa cesty) a jeho ikona zo súborov prečítaných z tar.
fn vyber_z_taru(tar: &CitacTar) -> ZBalika {
    let mut desktopy: Vec<&(String, Vec<u8>)> =
        tar.subory.iter().filter(|(c, _)| c.starts_with("usr/share/applications/")).collect();
    desktopy.sort_by(|a, b| a.0.cmp(&b.0));
    let d = desktopy.iter().find_map(|(_, v)| citaj_desktop(&String::from_utf8_lossy(v)))?;
    let cesty = tar.subory.iter().map(|(c, _)| c.as_str()).chain(tar.odkazy.iter().map(|(c, _)| c.as_str()));
    let ikona = d
        .ikona
        .as_deref()
        .and_then(|i| vyber_ikonu(cesty, i))
        .and_then(|(c, _)| tar.obsah(&c))
        .filter(|png| png.starts_with(&orchidea_formaty::png::PODPIS))
        .map(<[u8]>::to_vec);
    Some((d, ikona))
}

// ---------------------------------------------------------------------------------------------------------------
// Domov: dlaždica pri štarte (pamäť) a vo vlákne (balík)
// ---------------------------------------------------------------------------------------------------------------

/// Meno a ikona dlaždice aplikácie hybridu pre Domov – rovnaký mechanizmus ako vlastná dlaždica servera médií
/// (vlastník 6. 12., C `Domov::nastav_dlazdicu`): ikona ako bajty PNG, dekóduje a zmenší ju Domov (H170: cez celú
/// dlaždicu, priehľadné body ukážu pozadie Domova). `Debug` nevypíše nič z mena ani ikony (súkromné).
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Dlazdica {
    /// meno aplikácie v jazyku Domova; `None` = ešte nie je známe – meno z katalógu Domova
    pub meno: Option<String>,
    /// bajty PNG; `None` = naša ikona doplnku
    pub ikona: Option<Vec<u8>>,
}

impl std::fmt::Debug for Dlazdica {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Dlazdica(meno {}, ikona {})", self.meno.is_some(), self.ikona.is_some())
    }
}

/// Dlaždica pre Domov a riadok záznamu (bez mena).
#[derive(Debug, Default)]
pub struct PreDomov {
    /// `Some` = dlaždica sa ukáže (meno a ikona, ak sú známe)
    pub dlazdica: Option<Dlazdica>,
    /// pamäť nie je platná a balík sa ešte dá skúsiť prečítať (volať znova s `z_balika`, vo vlákne)
    pub treba_balik: bool,
    pub zaznam: String,
}

/// `doplnok=` z HYBRID.TXT (R421), ak je.
fn vyber_z_hybrid_txt(text: &str) -> Option<String> {
    text.lines().find_map(|r| {
        let (k, v) = r.trim().trim_start_matches('\u{feff}').split_once('=')?;
        (k.trim() == "doplnok" && !v.trim().is_empty()).then(|| v.trim().to_string())
    })
}

/// Dlaždica z nosiča pripojeného v `koren` (priečinok s `HYBRID/`): hybridný obraz a balík s aplikáciou?
/// Pamäť platí, keď jej kľúč patrí niektorému vybranému balíku; inak pri `z_balika` čítanie z `.deb` a zápis pamäte.
pub fn dlazdica_z_nosica(
    koren: &Path,
    vyber: Option<&str>,
    jazyk: &str,
    z_balika: bool,
    zrusit: &AtomicBool,
) -> PreDomov {
    let mut p = PreDomov::default();
    if !koren.join(OBRAZ_NA_NOSICI).is_file() {
        p.zaznam = "dlaždica aplikácie: nie (na karte nie je hybridný obraz)".into();
        return p;
    }
    let balicky = vybrane_balicky(&koren.join(DOPLNKY_NA_NOSICI), vyber);
    if balicky.is_empty() {
        p.zaznam = format!("dlaždica aplikácie: nie (v {DOPLNKY_NA_NOSICI}/ nie je balík .deb)");
        return p;
    }
    let dlazdica = |mena: &[(String, String)], png: Option<&[u8]>| Dlazdica {
        meno: meno_pre_jazyk(mena, jazyk),
        ikona: png.map(<[u8]>::to_vec),
    };
    let priecinok = koren.join(PAMAT_NA_NOSICI);
    if let Some(m) = citaj_pamat(&priecinok).filter(|m| balicky.iter().any(|(k, _)| *k == m.kluc)) {
        p.zaznam =
            format!("dlaždica aplikácie: {}", riadok_zaznamu("vyrovnávacia pamäť", m.ikona.as_deref()));
        p.dlazdica = Some(dlazdica(&m.mena, m.ikona.as_deref()));
        return p;
    }
    if !z_balika {
        p.zaznam = "dlaždica aplikácie: áno, meno a ikona zatiaľ všeobecné (čítam balík)".into();
        p.dlazdica = Some(Dlazdica::default());
        p.treba_balik = true;
        return p;
    }
    let mut chyba = None;
    for (k, b) in &balicky {
        match z_balika_deb(b, zrusit) {
            Ok(Some((d, ikona))) => {
                let riadok = riadok_zaznamu("z .deb", ikona.as_deref());
                p.dlazdica = Some(dlazdica(&d.mena, ikona.as_deref()));
                let ulozene = match zapis_pamat(&priecinok, &Pamat { kluc: k.clone(), mena: d.mena, ikona }) {
                    Ok(()) => format!("uložené do {PAMAT_NA_NOSICI}/"),
                    Err(e) => format!("vyrovnávacia pamäť sa nezapísala ({e})"),
                };
                p.zaznam = format!("dlaždica aplikácie: {riadok}, {ulozene}");
                return p;
            }
            Ok(None) => {}
            Err(e) => {
                chyba.get_or_insert(e);
            }
        }
    }
    match chyba {
        // balík sa nedal prečítať (xz, zstd …) – aplikácia v ňom asi je: dlaždica so všeobecným menom a ikonou
        Some(e) => {
            p.zaznam = format!("dlaždica aplikácie: áno, meno a ikona všeobecné – {e}");
            p.dlazdica = Some(Dlazdica::default());
        }
        None => p.zaznam = "dlaždica aplikácie: nie (v balíku nie je súbor .desktop aplikácie)".into(),
    }
    p
}

/// Bod pripojenia nosiča hybridu v procese Domova (`klic --tv`) – len na čas zisťovania.
const BOD_DOMOVA: &str = "/run/tv-hybrid";

/// Dlaždica pre Domov z karty `disk` (`mmcblk0`, `sda` …): `HYBRID/` na 2.–4. oddiele FAT32, potom na prvom (R420);
/// oddiel je pripojený len počas zisťovania (na X96 USB kľúč – vnútorná pamäť nikdy). `jazyk` = kód Domova.
pub fn pre_domov(disk: &str, jazyk: &str, z_balika: bool, zrusit: &AtomicBool) -> PreDomov {
    let Some(prvy) = crate::zaznam::nosic_spustaciho(Some(disk)) else {
        return PreDomov {
            zaznam: "dlaždica aplikácie: nie (karta bez oddielu FAT)".into(),
            ..Default::default()
        };
    };
    let vyber = File::open(format!("/dev/{disk}"))
        .ok()
        .and_then(|mut f| sklenik_karta::citaj_subor(&mut f, SUBOR_HYBRID).ok())
        .and_then(|t| vyber_z_hybrid_txt(&String::from_utf8_lossy(&t)));
    if fs::create_dir_all(BOD_DOMOVA).is_err() {
        return PreDomov {
            zaznam: format!("dlaždica aplikácie: nie ({BOD_DOMOVA} sa nevytvoril)"),
            ..Default::default()
        };
    }
    // H489: Domov zabitý uprostred čítania balíka nechal oddiel pripojený – druhé pripojenie na to isté miesto by jadro
    // odmietlo (`EBUSY`) a dlaždica by do reštartu krabičky zmizla
    static ZVYSOK: std::sync::Once = std::sync::Once::new();
    ZVYSOK.call_once(|| while crate::sys::odpoj_s(BOD_DOMOVA, true).is_ok() {});
    let priznaky =
        crate::sys::MS_NOSUID | crate::sys::MS_NODEV | crate::sys::MS_NOEXEC | crate::sys::MS_NOATIME;
    for (oddiel, _) in crate::hybrid::oddiely_pre_hybrid(disk, &prvy) {
        if crate::sys::pripoj_s_volbami(
            &format!("/dev/{oddiel}"),
            BOD_DOMOVA,
            "vfat",
            priznaky,
            crate::sys::VOLBY_FAT,
        )
        .is_err()
        {
            continue;
        }
        let je = Path::new(BOD_DOMOVA).join(OBRAZ_NA_NOSICI).is_file();
        let p =
            je.then(|| dlazdica_z_nosica(Path::new(BOD_DOMOVA), vyber.as_deref(), jazyk, z_balika, zrusit));
        if crate::sys::odpoj(BOD_DOMOVA).is_err() {
            let _ = crate::sys::odpoj_s(BOD_DOMOVA, true);
        }
        if let Some(p) = p {
            return p;
        }
    }
    PreDomov {
        zaznam: "dlaždica aplikácie: nie (na karte nie je hybridný obraz)".into(),
        ..Default::default()
    }
}

/// Dlaždica aplikácie hybridu (S2) do zoznamu aplikácií Domova – najviac raz, na miesto podľa jediného poradia
/// `vzhlad::ikony_aplikacii::PORADIE_DOMOVA` (H253 – vlastník 12. 12. večer, nahrádza H242 z 11:07): LÝRA →
/// S3 (server médií) → Živá TV → S2 → Web → ostatné; teda vpravo od Živej TV (bez nej za S3, inak za LÝRU). (Domov
/// to isté poradie zaistí aj sám – C `poradie_aplikacii`; tu kvôli zoznamu v údajoch a skúškam.)
pub fn zarad_dlazdicu(aplikacie: &mut Vec<orchidea_vzhlad::ikony_aplikacii::Aplikacia>) {
    use orchidea_vzhlad::ikony_aplikacii::{Aplikacia, zorad_pre_domov};
    if !aplikacie.contains(&Aplikacia::Doplnok) {
        aplikacie.push(Aplikacia::Doplnok);
    }
    zorad_pre_domov(aplikacie);
}

#[cfg(test)]
mod skusky {
    use super::*;

    const DESKTOP: &str = "[Desktop Entry]\nType=Application\nName=Skúšobná aplikácia\nName[sk]=Skúška SK\n\
                           Name[cs_CZ]=Zkouška CZ\nName[de]=Probe\nIcon=skusobna-ikona\nExec=/opt/Skuska/skuska %U\n\
                           Categories=AudioVideo;\n\n[Desktop Action Nove]\nName=Iné okno\nIcon=ina\n";

    #[test]
    fn desktop_meno_lokalizovane_a_ikona() {
        let d = citaj_desktop(DESKTOP).unwrap();
        assert_eq!(d.ikona.as_deref(), Some("skusobna-ikona"));
        assert_eq!(meno_pre_jazyk(&d.mena, "sk").as_deref(), Some("Skúška SK"));
        assert_eq!(meno_pre_jazyk(&d.mena, "cs").as_deref(), Some("Zkouška CZ"));
        assert_eq!(meno_pre_jazyk(&d.mena, "en").as_deref(), Some("Skúšobná aplikácia"));
        // skupina akcie nemení meno ani ikonu aplikácie
        assert_eq!(d.mena.len(), 4);
        // úniky a modifikátor @
        let d = citaj_desktop("[Desktop Entry]\nType=Application\nExec=a\nName=Raz\\sDva\nName[sk@x]=SK\n")
            .unwrap();
        assert_eq!(meno_pre_jazyk(&d.mena, "en").as_deref(), Some("Raz Dva"));
        assert_eq!(meno_pre_jazyk(&d.mena, "sk").as_deref(), Some("SK"));
        // nie aplikácia, skrytá, bez Exec
        assert!(citaj_desktop("[Desktop Entry]\nType=Link\nName=x\nExec=a\n").is_none());
        assert!(
            citaj_desktop("[Desktop Entry]\nType=Application\nName=x\nExec=a\nNoDisplay=true\n").is_none()
        );
        assert!(citaj_desktop("[Desktop Entry]\nType=Application\nName=x\n").is_none());
    }

    #[test]
    fn vyber_ikony_podla_velkosti() {
        let s = [
            "usr/share/icons/hicolor/48x48/apps/ik.png",
            "usr/share/icons/hicolor/512x512/apps/ik.png",
            "usr/share/icons/hicolor/256x256@2/apps/ik.png",
            "usr/share/icons/hicolor/1024x1024/apps/ina.png",
            "usr/share/icons/hicolor/scalable/apps/ik.svg",
            "usr/share/icons/hicolor/128x128/mimetypes/ik.png",
            "usr/share/pixmaps/ik.png",
            "opt/App/logo.png",
        ];
        // 256x256@2 = 512 bodov, rovnako ako 512x512 – vyhrá ktorákoľvek z nich s veľkosťou 512
        let (c, v) = vyber_ikonu(s, "ik").unwrap();
        assert_eq!(v, 512);
        assert!(c.contains("/512x512/") || c.contains("/256x256@2/"), "{c}");
        assert_eq!(vyber_ikonu(s, "ik.png").unwrap().1, 512);
        assert_eq!(
            vyber_ikonu(s, "ina").unwrap(),
            ("usr/share/icons/hicolor/1024x1024/apps/ina.png".into(), 1024)
        );
        assert_eq!(
            vyber_ikonu(s[6..].iter().copied(), "ik").unwrap(),
            ("usr/share/pixmaps/ik.png".into(), 0)
        );
        assert_eq!(vyber_ikonu(s, "/opt/App/logo.png").unwrap(), ("opt/App/logo.png".into(), 0));
        assert_eq!(vyber_ikonu(s, "ziadna"), None);
        assert_eq!(vyber_ikonu(s[4..5].iter().copied(), "ik"), None, "SVG nie");
        assert_eq!(velkost_priecinka("64x64"), Some(64));
        assert_eq!(velkost_priecinka("64x32"), None);
        assert_eq!(velkost_priecinka("scalable"), None);
    }

    fn png_skusobny(w: usize, h: usize) -> Vec<u8> {
        use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
        let v: Vec<u8> =
            (0..w * h).flat_map(|i| [(i % 251) as u8, 40, 200, if i % 2 == 0 { 255 } else { 0 }]).collect();
        let o = Obraz::novy(w, h, Model::Rgb, true, Vzorky::U8(v)).unwrap();
        orchidea_formaty::png::zapis(&o, &orchidea_formaty::png::NastaveniePng::default()).unwrap()
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("klic-h37-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn vyrovnavacia_pamat_zapis_a_citanie() {
        let d = docasny("pamat");
        let p = Pamat {
            kluc: "0123456789abcdef".into(),
            mena: vec![(String::new(), "Skúška".into()), ("sk".into(), "Skúška SK".into())],
            ikona: Some(png_skusobny(4, 4)),
        };
        zapis_pamat(&d, &p).unwrap();
        assert_eq!(citaj_pamat(&d).unwrap(), p);
        // nový balík bez ikony – stará ikona zmizne
        let p2 =
            Pamat {
                kluc: "fedcba9876543210".into(), mena: vec![(String::new(), "Iná".into())], ikona: None
            };
        zapis_pamat(&d, &p2).unwrap();
        assert_eq!(citaj_pamat(&d).unwrap(), p2);
        assert!(!d.join(SUBOR_IKONA).exists());
        fs::remove_file(d.join(SUBOR_MENO)).unwrap();
        assert_eq!(citaj_pamat(&d), None);
        let _ = fs::remove_dir_all(&d);
    }

    /// Hlavička tar ustar s kontrolným súčtom.
    fn tar_hlavicka(meno: &str, velkost: usize, typ: u8, odkaz: &str) -> Vec<u8> {
        let mut h = vec![0u8; 512];
        h[..meno.len()].copy_from_slice(meno.as_bytes());
        h[100..107].copy_from_slice(b"0000644");
        h[124..135].copy_from_slice(format!("{velkost:011o}").as_bytes());
        h[156] = typ;
        h[157..157 + odkaz.len()].copy_from_slice(odkaz.as_bytes());
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        h[148..156].copy_from_slice(b"        ");
        let s: u32 = h.iter().map(|&b| u32::from(b)).sum();
        h[148..155].copy_from_slice(format!("{s:06o}\0").as_bytes());
        h
    }

    fn tar(subory: &[(&str, &[u8])], odkazy: &[(&str, &str)]) -> Vec<u8> {
        let mut t = Vec::new();
        for (m, d) in subory {
            if m.len() > 99 {
                // GNU dlhé meno
                t.extend(tar_hlavicka("././@LongLink", m.len() + 1, b'L', ""));
                let mut v = m.as_bytes().to_vec();
                v.push(0);
                v.resize(v.len().next_multiple_of(512), 0);
                t.extend(v);
                t.extend(tar_hlavicka("kratke", d.len(), b'0', ""));
            } else {
                t.extend(tar_hlavicka(m, d.len(), b'0', ""));
            }
            let mut v = d.to_vec();
            v.resize(v.len().next_multiple_of(512), 0);
            t.extend(v);
        }
        for (m, c) in odkazy {
            t.extend(tar_hlavicka(m, 0, b'2', c));
        }
        t.extend([0u8; 1024]);
        t
    }

    fn ar(clenovia: &[(&str, &[u8])]) -> Vec<u8> {
        let mut a = b"!<arch>\n".to_vec();
        for (m, d) in clenovia {
            a.extend(format!("{m:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", 0, 0, 0, 100644, d.len()).as_bytes());
            a.extend(*d);
            if d.len() % 2 == 1 {
                a.push(b'\n');
            }
        }
        a
    }

    /// gzip s jedným členom: blok DEFLATE „uložený“ (RFC 1951 3.2.4) po 65 535 bajtoch, CRC-32 a dĺžka.
    fn gzip(d: &[u8]) -> Vec<u8> {
        let mut g = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 255];
        let kusy: Vec<&[u8]> = if d.is_empty() { vec![&[][..]] } else { d.chunks(65_535).collect() };
        for (i, k) in kusy.iter().enumerate() {
            g.push(u8::from(i + 1 == kusy.len()));
            let n = k.len() as u16;
            g.extend(n.to_le_bytes());
            g.extend((!n).to_le_bytes());
            g.extend(*k);
        }
        g.extend(orchidea_formaty::kontrola::crc32(d).to_le_bytes());
        g.extend((d.len() as u32).to_le_bytes());
        g
    }

    #[test]
    fn balik_deb_gzip_a_nezbaleny() {
        let png = png_skusobny(8, 8);
        let mala = png_skusobny(2, 2);
        let dlhe = format!("./usr/share/icons/hicolor/512x512/apps/{}.png", "dlhe-meno-ikony-".repeat(6));
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=Skúška\nExec=skuska\nIcon={}\n",
            dlhe.rsplit('/').next().unwrap().trim_end_matches(".png")
        );
        let t = tar(
            &[
                ("./opt/Skuska/velky.bin", &vec![7u8; 300_000]),
                ("./usr/share/applications/skuska.desktop", desktop.as_bytes()),
                ("./usr/share/icons/hicolor/16x16/apps/x.png", &mala),
                (&dlhe, &png),
            ],
            &[],
        );
        let docasne = docasny("deb");
        for (meno, data) in [("data.tar.gz", gzip(&t)), ("data.tar", t.clone())] {
            let deb = ar(&[("debian-binary", b"2.0\n"), ("control.tar.gz", &gzip(b"x")), (meno, &data)]);
            let subor = docasne.join("skuska.deb");
            fs::write(&subor, deb).unwrap();
            let (d, ikona) = z_balika_deb(&subor, &AtomicBool::new(false)).unwrap().unwrap();
            assert_eq!(meno_pre_jazyk(&d.mena, "sk").as_deref(), Some("Skúška"), "{meno}");
            assert_eq!(ikona.as_deref(), Some(&png[..]), "{meno}: najväčšia ikona cez dlhé meno GNU");
        }
        // odkaz na ikonu, ikona v pixmaps
        let t = tar(
            &[
                (
                    "usr/share/applications/a.desktop",
                    b"[Desktop Entry]\nType=Application\nName=A\nExec=a\nIcon=ik\n",
                ),
                ("opt/A/ikona.png", &png),
            ],
            &[("usr/share/pixmaps/ik.png", "../../../opt/A/ikona.png")],
        );
        let deb = ar(&[("debian-binary", b"2.0\n"), ("data.tar.gz", &gzip(&t))]);
        fs::write(docasne.join("b.deb"), deb).unwrap();
        let (_, ikona) = z_balika_deb(&docasne.join("b.deb"), &AtomicBool::new(false)).unwrap().unwrap();
        assert_eq!(ikona.as_deref(), Some(&png[..]), "ikona cez symbolický odkaz");
        // bez aplikácie
        let deb = ar(&[("debian-binary", b"2.0\n"), ("data.tar", &tar(&[("usr/lib/x.so", b"x")], &[]))]);
        fs::write(docasne.join("c.deb"), deb).unwrap();
        assert_eq!(z_balika_deb(&docasne.join("c.deb"), &AtomicBool::new(false)), Ok(None));
        // xz – vlastný dekompresor nemáme
        let deb = ar(&[("debian-binary", b"2.0\n"), ("data.tar.xz", b"\xFD7zXZ\0")]);
        fs::write(docasne.join("d.deb"), deb).unwrap();
        assert!(z_balika_deb(&docasne.join("d.deb"), &AtomicBool::new(false)).unwrap_err().contains("xz"));
        // zrušenie
        let deb = ar(&[("data.tar.gz", &gzip(&tar(&[("a", &vec![0u8; 600_000])], &[])))]);
        fs::write(docasne.join("e.deb"), deb).unwrap();
        assert!(z_balika_deb(&docasne.join("e.deb"), &AtomicBool::new(true)).is_err());
        assert!(z_balika_deb(&docasne.join("chyba.deb"), &AtomicBool::new(false)).is_err());
        let _ = fs::remove_dir_all(&docasne);
    }

    #[test]
    fn tar_pax_cesta_a_kontrolny_sucet() {
        let pax = b"32 path=usr/share/pixmaps/p.png\n";
        let mut t = tar_hlavicka("PaxHeaders/p", pax.len(), b'x', "");
        let mut v = pax.to_vec();
        v.resize(512, 0);
        t.extend(v);
        t.extend(tar_hlavicka("kratke", 3, b'0', ""));
        let mut v = b"PNG".to_vec();
        v.resize(512, 0);
        t.extend(v);
        let mut c = CitacTar::default();
        // po kúskoch po 100 bajtoch
        for k in t.chunks(100) {
            c.pridaj(k).unwrap();
        }
        assert_eq!(c.subory, vec![("usr/share/pixmaps/p.png".to_string(), b"PNG".to_vec())]);
        let mut zla = tar_hlavicka("a", 0, b'0', "");
        zla[0] = b'b';
        assert!(CitacTar::default().pridaj(&zla).is_err());
        assert_eq!(normalizuj("./usr/../etc"), None);
        assert_eq!(rozvin("usr/share/pixmaps/../../../opt/a.png").as_deref(), Some("opt/a.png"));
        assert_eq!(cislo_tar(b"0000017\0"), Some(15));
    }

    /// Nosič so skúšobným obrazom, balíkom a vrstvou (namiesto dátového obrazu) – pamäť, výber, podmienky dlaždice.
    #[test]
    fn dlazdica_podmienky_a_pamat() {
        let k = docasny("nosic");
        let nic = AtomicBool::new(false);
        // bez obrazu – žiadna dlaždica
        let p = dlazdica_z_nosica(&k, None, "sk", true, &nic);
        assert!(p.dlazdica.is_none() && !p.treba_balik, "{}", p.zaznam);
        fs::create_dir_all(k.join("HYBRID/doplnky")).unwrap();
        fs::write(k.join(OBRAZ_NA_NOSICI), b"hsqs").unwrap();
        // obraz bez balíka – žiadna dlaždica
        assert!(dlazdica_z_nosica(&k, None, "sk", true, &nic).dlazdica.is_none());
        // balík (xz) – dlaždica so všeobecným menom; bez z_balika najprv „treba balík“
        let deb = ar(&[("debian-binary", b"2.0\n"), ("data.tar.xz", b"\xFD7zXZ\0")]);
        fs::write(k.join("HYBRID/doplnky/aplikacia_1.0_arm64.deb"), &deb).unwrap();
        let p = dlazdica_z_nosica(&k, None, "sk", false, &nic);
        assert!(p.treba_balik);
        assert_eq!(p.dlazdica, Some(Dlazdica::default()));
        let p = dlazdica_z_nosica(&k, None, "sk", true, &nic);
        assert!(!p.treba_balik && p.dlazdica == Some(Dlazdica::default()), "{}", p.zaznam);
        // doplnok= iného balíka – nič nevybrané
        assert!(dlazdica_z_nosica(&k, Some("iny"), "sk", true, &nic).dlazdica.is_none());
        // pomocník po rozbalení: vrstva doplnku v „dátovom obraze“ → pamäť na nosiči
        let (kluc, _) = crate::hybrid::doplnky_v_priecinku(&k.join("HYBRID/doplnky")).unwrap().remove(0);
        let data = k.join("data");
        let vrstva = data.join("doplnky").join(&kluc);
        fs::create_dir_all(vrstva.join("usr/share/applications")).unwrap();
        fs::create_dir_all(vrstva.join("usr/share/icons/hicolor/64x64/apps")).unwrap();
        fs::create_dir_all(vrstva.join("opt/S")).unwrap();
        fs::write(vrstva.join("usr/share/applications/s.desktop"), DESKTOP).unwrap();
        let png = png_skusobny(64, 64);
        fs::write(vrstva.join("opt/S/ikona.png"), &png).unwrap();
        // absolútny odkaz – rozvinie sa vo vrstve, nie v systéme hostiteľa
        std::os::unix::fs::symlink(
            "/opt/S/ikona.png",
            vrstva.join("usr/share/icons/hicolor/64x64/apps/skusobna-ikona.png"),
        )
        .unwrap();
        let r = uloz_po_rozbaleni(&k.join(DOPLNKY_NA_NOSICI), data.to_str().unwrap(), None).unwrap();
        assert!(r.contains("áno, ikona 64×64") && !r.contains("Skúš"), "{r}");
        // skúšobný priečinok doplnkov (nie …/HYBRID/doplnky) – pamäť sa nepíše
        assert_eq!(uloz_po_rozbaleni(&data, data.to_str().unwrap(), None), None);
        let p = dlazdica_z_nosica(&k, None, "sk", false, &nic);
        let d = p.dlazdica.unwrap();
        assert!(!p.treba_balik && !p.zaznam.contains("Skúš"), "{}", p.zaznam);
        assert_eq!(d.meno.as_deref(), Some("Skúška SK"));
        let h = orchidea_formaty::png::citaj_hlavicku(d.ikona.as_deref().unwrap()).unwrap();
        assert_eq!((h.sirka, h.vyska), (64, 64), "ikona ako bajty PNG – dekóduje ju Domov (nastav_dlazdicu)");
        assert!(!format!("{d:?}").contains("Skúš"), "Debug neukáže meno");
        // zmenený balík (iná veľkosť) – pamäť neplatí
        fs::write(k.join("HYBRID/doplnky/aplikacia_1.0_arm64.deb"), [&deb[..], b"xx"].concat()).unwrap();
        assert!(dlazdica_z_nosica(&k, None, "sk", false, &nic).treba_balik);
        let _ = fs::remove_dir_all(&k);
    }

    /// H242 (vlastník 12. 12. 11:07, nahrádza H161 9. 12. 14:42): S2 vľavo od Živej TV – za S3, ak je, inak za
    /// LÝRU; Živá TV a Web za S2; ostatné ďalej v doterajšom poradí; najviac jedna dlaždica S2.
    #[test]
    fn poradie_dlazdic_a_hybrid_txt() {
        use orchidea_vzhlad::ikony_aplikacii::Aplikacia as A;
        let mut v = vec![A::Lyra, A::ZivaTv, A::Nastavenia];
        zarad_dlazdicu(&mut v);
        assert_eq!(v, [A::Lyra, A::ZivaTv, A::Doplnok, A::Nastavenia]);
        zarad_dlazdicu(&mut v);
        assert_eq!(v.iter().filter(|a| **a == A::Doplnok).count(), 1);
        let mut v = vec![A::Lyra, A::MedialnyServer, A::ZivaTv];
        zarad_dlazdicu(&mut v);
        assert_eq!(v, [A::Lyra, A::MedialnyServer, A::ZivaTv, A::Doplnok]);
        let mut v = vec![A::Lyra, A::MedialnyServer, A::FilmySerialy, A::Nastavenia];
        zarad_dlazdicu(&mut v);
        assert_eq!(v, [A::Lyra, A::MedialnyServer, A::Doplnok, A::FilmySerialy, A::Nastavenia]);
        let mut v = vec![A::FilmySerialy, A::Lyra];
        zarad_dlazdicu(&mut v);
        assert_eq!(v, [A::Lyra, A::Doplnok, A::FilmySerialy]);
        // zoznam KLÍČa (`tv_obrazovka::udaje`) s Webom: LÝRA, S3, Živá TV, S2, Web, potom ostatné (H253)
        let mut v =
            vec![A::Lyra, A::MedialnyServer, A::ZivaTv, A::StavKrabicky, A::WebovyPrehliadac, A::Nastavenia];
        zarad_dlazdicu(&mut v);
        let cakane = [
            A::Lyra,
            A::MedialnyServer,
            A::ZivaTv,
            A::Doplnok,
            A::WebovyPrehliadac,
            A::StavKrabicky,
            A::Nastavenia,
        ];
        assert_eq!(v, cakane);
        assert_eq!(vyber_z_hybrid_txt("# x\nprogram=doplnok\ndoplnok = abc \n").as_deref(), Some("abc"));
        assert_eq!(vyber_z_hybrid_txt("program=doplnok\n"), None);
        assert_eq!(locale_jazyka("sk"), "sk_SK");
    }
}

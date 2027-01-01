//! Zberač meraní (LOVEC ZBERAČ, R247) – beží na počítači vlastníka a prijíma výsledky meraní krabičiek
//! ORCHIDEA OS v miestnej sieti; ukladá ich do priečinka MERANIA, ktorý číta aj relácia A.
//!
//! R253: okno nikdy nezastaví prenos – krabička dostane potvrdenie skôr, než sa vypíše riadok, riadky píše
//! samostatné vlákno.
//!
//! **Windows: okno so štyrmi kartami** (modul `okno`, údaje z modulu `prehlad`) namiesto čierneho okna konzoly –
//! program je v podsystéme GUI. Krížik okno len skryje do oblasti oznámení (ikona pri hodinách), zberač beží
//! ďalej vo vláknach. Príkazy z príkazového riadka (`--balik`, `--server`) píšu do okna príkazového riadka,
//! presmerovanie (`> popis.txt`, rúra v CI) funguje ako doteraz. Druhé spustenie len ukáže okno bežiaceho zberača.
//!
//! Prvé spustenie sa opýta na priečinok MERANIA (Windows v okne) a zapne spúšťanie po prihlásení (Windows, rovno
//! do oblasti oznámení). Kľúč domácnosti vytvorí ORCHIDEA Zapisovač pri prvom zápise karty – zberač ho číta pri
//! každom spojení.
//!
//! Príkazy: `orchidea-zberac` · `orchidea-zberac --priecinok <cesta>` · `--bez-spustania` (nezapne spúšťanie po
//! prihlásení) · `--skryte` (Windows: len ikona v oblasti oznámení – spustenie po prihlásení) · `--adresa <ipv6>
//! --porty <hladanie> <prenos>` (skúšky) · `--balik <priečinok> <druh> <procesor> <verzia> <čas>` (R264: zapíše
//! `popis.txt` balíka aktualizácie – nástroj CI) · `--media <priečinok>` (A18: vypíše zoznam skúšobných médií
//! `media.txt` – nástroj CI) · `--domace-podpis`, `--domace-over` (H505: podpis balíkov pre domáce krabičky, server
//! a PC, pozri [`domace`]) · `--kanal-vydanie <priečinok KLUCE> <priečinok balíka> <výstup>
//! [stabilny|skuska]` (H350: kanál obrazu u používateľa – `sklenik_korene::kanal`; H356: voľba kanála) ·
//! `--windows-vydanie`, `--windows-over` (H507: program pre Windows, pozri [`vydanie_windows`]) ·
//! `--kanal-kluce`, `--kluce-zaloha`, `--kluce-obnova` (H500: tajné kľúče vydavateľa, pozri [`kluce`]),
//! `--kluce-odtlacok` (H503: odtlačok verejných kľúčov v programe).
//!
//! R264: aktualizácie krabičiek a samotného zberača z podpriečinka `_aktualizacia` (pozri [`aktualizacia`]).
//!
//! H162: meno a ikona dlaždíc S2 a S3 na Domove pre všetky krabičky z podpriečinka `_domov` (pozri [`domov`]) – PC
//! ho len číta, serveru ho posiela ako balík pri synchronizácii, krabičkám ho dáva server (alebo PC bez servera).
//!
//! H217: krajina pôvodu titulov – krabičky sa pýtajú číslami IMDb a TMDB, zberač odpovedá z `_krajiny\KRAJINY.TXT`
//! (len pridávanie riadkov); server zberača neznáme hľadá vo Wikidata a TMDB (pozri [`krajiny`]).
//!
//! H212: verejné tematické zoznamy – krabička vlastníka posiela výťah, zberač ho zapíše do `_verejne-zoznamy`
//! (pozri [`verejne`]); PC si zmenené súbory stiahne celé (synchronizácia).

// Windows: program s oknom – pri spustení dvojklikom bez čierneho okna konzoly (skúšky ostávajú v konzole)
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod aktualizacia;
// H306: súhrn chýb a anomálií krabičiek (CHYBY_DENNIK_*, CHYBY_SUHRN_*)
mod chyby;
// H162: meno a ikona dlaždíc S2 a S3 na Domove z priečinka `_domov` – balík PC → server → krabičky
mod domov;
// H505: podpis balíkov pre domáce krabičky, server a PC (nástroj vlastníka)
mod domace;
mod export;
#[cfg(any(windows, test))]
mod farby;
#[cfg(any(windows, test))]
mod grafy;
// H360: hlásenia z krabičiek u používateľa (mimo LAN) – server sťahuje šifrované z relé, PC dešifruje
mod hlasenia;
// H306: merač internetu domácnosti, HYFA.TXT a koordinácia Hýfy (SIET_INTERNET_*)
mod internet;
// H500: tajné kľúče vydavateľa na počítači vlastníka – tvorba, záloha heslom, obnova
mod kluce;
// H477: hlásenia problému z krabičiek v domácej sieti (text a fotka do `_problemy`)
mod nasadenie;
#[cfg(windows)]
mod okno;
mod pocasie;
// H505: najvyšší prijatý čas zostavenia (server a PC)
mod podpis;
mod problemy;
mod siet;
mod sklad;
// H503: skripty KLUCE-*.bat zabudované v programe
mod skripty;
// H17: služba sledovania pozretého – nastavenie z okna (PC), odovzdanie serveru a krabičkám, overenie tokenu
mod sledovanie;
mod spojenia;
mod stahovanie;
mod synchronizacia;
// H206: pravidlá tematických zoznamov S3 (`_domov\TEMATICKE-ZOZNAMY.TXT`) – samostatná cesta PC → server → krabička
mod tematicke;
// H217: krajina pôvodu titulov – pamäť `_krajiny`, hľadanie vo Wikidata a TMDB (len server zberača)
mod krajiny;
// H430 (D): týždenný zoznam rádií LÝRY – len server, len domáca sieť (krok R6)
mod radia;
mod rele;
// H428: jazyk originálu a anglický názov titulov – pamäť `_krajiny\JAZYKY.TXT` (tá istá žiadosť a vlákno ako krajiny)
mod jazyky;
/// H460: uložená knižnica titulov S3 krabičiek (nahrá jedna, ostatné stiahnu).
mod kniznica_s3;
// H252: spoločná pamäť označení S3 krabičiek (id položky → TMDB, IMDb)
mod oznacenia_s3;
// A272: obrazy kariet z vydaní GitHub do OBRAZY\ (len zberač na PC – vlastník 16. 12. 2026 07:54)
mod obrazy;
// H212: verejné tematické zoznamy – výťah z krabičky vlastníka do `_verejne-zoznamy` (krabička → zberač)
mod verejne;
/// H507: podpis vydania programu ORCHIDEA pre Windows (len počítač vlastníka)
mod vydanie_windows;
// H484: pozadia šetriča Filmy z TMDB – zber na serveri do `_setric-pozadia`, zdroje so strážcom tempa
mod pozadia_tmdb;
mod pozadia_zdroje;
// H240: šetriče s fotkami z voľných zdrojov – sťahovanie na serveri do `_setrice`, balíky zip (server aj PC)
mod setrice;
// H335: ROZVRH.TXT – rozvrh práce krabičiek a stratégia obrázkov šetriča (PC → server)
mod rozvrh;
// H301: robot používateľ – riadky ROBOT do denníka dňa a denný súhrn v MERANIA (nič sa nemaže ani neprepisuje)
mod robot;
mod zoznam;

// čítanie priečinka meraní je v spoločnej knižnici – to isté číta okno zberača v programe ORCHIDEA pre Windows
#[cfg(any(not(windows), test))]
use sklenik_merania::cas::stredoeuropsky_posun_s;
use sklenik_merania::cas::{dni_od_1970, unix_s, z_unix};
use sklenik_merania::prehlad;
#[cfg(windows)]
use sklenik_merania::{beh, namaha};

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

fn cas() -> sklad::Cas {
    #[cfg(windows)]
    {
        windows::miestny_cas()
    }
    #[cfg(not(windows))]
    {
        // server zberača (RPi č. 7): stredoeurópsky čas ako PC vlastníka – denník servera sa s denníkom PC zhoduje
        let s = unix_s();
        z_unix(s + stredoeuropsky_posun_s(s))
    }
}

/// Čas UTC zo systémových hodín (skúšky).
#[cfg_attr(not(test), allow(dead_code))]
fn utc() -> sklad::Cas {
    z_unix(unix_s())
}

#[cfg(windows)]
mod windows {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        rok: u16,
        mesiac: u16,
        den_tyzdna: u16,
        den: u16,
        hodina: u16,
        minuta: u16,
        sekunda: u16,
        ms: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(cas: *mut SystemTime);
    }

    // R253 „Rýchla úprava“ konzoly (zastavovala výpis) odpadla: zberač vo Windows už konzolu nemá (okno, podsystém GUI)

    pub fn miestny_cas() -> crate::sklad::Cas {
        let mut c = SystemTime::default();
        // SAFETY: GetLocalTime vyplní štruktúru SYSTEMTIME, ktorá žije počas volania.
        unsafe { GetLocalTime(&mut c) };
        (c.rok as i32, c.mesiac as u32, c.den as u32, c.hodina as u32, c.minuta as u32, c.sekunda as u32)
    }
}

/// R266: denník zberača v priečinku MERANIA – každý riadok okna aj s dátumom, priebežne (relácia A ho číta).
const DENNIK: &str = sklenik_merania::subory::DENNIK_ZBERACA;
/// Pri tejto veľkosti sa denník premenuje na `_dennik-zberaca-RRRR-MM-DD_HH-MM-SS.txt` a začne sa nový.
/// **H327:** starší denník sa **nikdy nemaže** (v priečinku meraní sa nič nemaže) – predtým ostával len jeden
/// `_dennik-zberaca-stary.txt` a každý ďalší presun zmazal ten predošlý.
const DENNIK_NAJVIAC_B: u64 = 4 << 20;

/// Meno odloženého denníka s časom presunu; `poradie` > 1 pridá `-N` (v tej istej sekunde už taký je).
fn meno_stareho_dennika(c: sklad::Cas, poradie: u32) -> String {
    let zaklad = format!("_dennik-zberaca-{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", c.0, c.1, c.2, c.3, c.4, c.5);
    if poradie > 1 { format!("{zaklad}-{poradie}.txt") } else { format!("{zaklad}.txt") }
}

/// H327: presunie príliš veľký denník pod meno s časom `c`. Nič nemaže ani neprepíše: obsadené meno sa preskočí
/// (ďalšie poradie) a keď sa presun nepodarí, denník ostane a píše sa doň ďalej. Vráti nové meno.
fn odloz_dennik(cesta: &std::path::Path, c: sklad::Cas) -> Option<PathBuf> {
    for poradie in 1..=1000 {
        let stary = cesta.with_file_name(meno_stareho_dennika(c, poradie));
        // `rename` by existujúci súbor prepísal (zmazal) – preto najprv kontrola
        if stary.symlink_metadata().is_ok() {
            continue;
        }
        return std::fs::rename(cesta, &stary).is_ok().then_some(stary);
    }
    None
}
/// Posledné riadky denníka v pamäti (najviac 1000) – okno ich ukáže, aj keď sa denník nedá zapísať.
static POSLEDNE_RIADKY: std::sync::Mutex<std::collections::VecDeque<String>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// Otvorí denník na pripisovanie; príliš veľký najprv odloží pod meno s dátumom ([`odloz_dennik`]).
fn otvor_dennik(cesta: &std::path::Path) -> Option<std::fs::File> {
    if std::fs::metadata(cesta).is_ok_and(|m| m.len() >= DENNIK_NAJVIAC_B) {
        let _ = odloz_dennik(cesta, cas());
    }
    std::fs::OpenOptions::new().create(true).append(true).open(cesta).ok()
}

/// R253: riadky do okna píše samostatné vlákno – keď okno stojí, prenos ani ukladanie nečakajú.
/// R266: to isté vlákno ich pripisuje aj do denníka `dennik` (každý riadok hneď, s dátumom).
fn hlasatel(dennik: Option<PathBuf>) -> impl Fn(&str) + Send + Sync + 'static {
    let (tx, rx) = std::sync::mpsc::channel::<(sklad::Cas, String)>();
    let _ = std::thread::Builder::new().name("okno".into()).spawn(move || {
        let mut subor = dennik.as_deref().and_then(otvor_dennik);
        let mut zapisane = 0u64;
        // chyba zápisu do okna (println! by pri nej spadol) sa ticho preskočí – prenos beží ďalej
        for (c, t) in rx {
            let _ = writeln!(std::io::stdout(), "{:02}:{:02}:{:02}  {t}", c.3, c.4, c.5);
            let riadok = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}  {t}", c.0, c.1, c.2, c.3, c.4, c.5);
            if let Ok(mut p) = POSLEDNE_RIADKY.lock() {
                if p.len() >= 1000 {
                    p.pop_front();
                }
                p.push_back(riadok.clone());
            }
            if let Some(f) = subor.as_mut() {
                let riadok = riadok + "\r\n";
                if f.write_all(riadok.as_bytes()).is_ok() {
                    let _ = f.flush();
                    zapisane += riadok.len() as u64;
                }
                // občas skontrolovať veľkosť (denník beží týždne)
                if zapisane >= DENNIK_NAJVIAC_B / 8 {
                    zapisane = 0;
                    subor = dennik.as_deref().and_then(otvor_dennik);
                }
            }
        }
    });
    move |t: &str| {
        let _ = tx.send((cas(), t.to_string()));
    }
}

fn subor_nastavenia() -> Option<PathBuf> {
    sklenik_korene::zber::priecinok_nastavenia().map(|p| p.join("zberac.txt"))
}

fn nacitaj_priecinok() -> Option<PathBuf> {
    let t = std::fs::read_to_string(subor_nastavenia()?).ok()?;
    t.lines()
        .find_map(|r| r.strip_prefix("priecinok="))
        .map(|p| PathBuf::from(p.trim()))
        .filter(|p| !p.as_os_str().is_empty())
}

fn uloz_priecinok(p: &std::path::Path) -> std::io::Result<()> {
    let s = subor_nastavenia().ok_or_else(|| std::io::Error::other("priečinok nastavenia nie je známy"))?;
    if let Some(d) = s.parent() {
        std::fs::create_dir_all(d)?;
    }
    // ostatné riadky (vzhľad okna `tema=`) ostanú
    let ostatne: String = std::fs::read_to_string(&s)
        .unwrap_or_default()
        .lines()
        .filter(|r| !r.starts_with("priecinok=") && !r.starts_with('#') && !r.trim().is_empty())
        .map(|r| format!("{r}\n"))
        .collect();
    std::fs::write(s, format!("# ORCHIDEA – zberač meraní (R247)\npriecinok={}\n{ostatne}", p.display()))
}

fn predvoleny_priecinok() -> PathBuf {
    let domov = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default();
    domov.join("Documents").join("ORCHIDEA").join("MERANIA")
}

/// Príkaz v priečinku Po spustení (Windows).
fn subor_spustania() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    Some(
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("ORCHIDEA zberac.cmd"),
    )
}

/// Windows: zberač sa spustí sám po prihlásení (príkaz v priečinku Po spustení) – rovno do oblasti oznámení
/// (`--skryte`, okno sa otvorí ikonou pri hodinách).
fn zapni_spustanie() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = subor_spustania()?;
    let text = format!("@echo off\r\nstart \"ORCHIDEA zberac\" \"{}\" --skryte\r\n", exe.display());
    if std::fs::read_to_string(&p).is_ok_and(|t| t == text) {
        return Some(p);
    }
    std::fs::write(&p, text).ok()?;
    Some(p)
}

/// Chyba pred štartom: do príkazového riadka a vo Windows (okno) aj ako správa – zberač bez konzoly by inak skončil
/// potichu.
fn koniec_s_chybou(s_oknom: bool, t: &str) -> ! {
    eprintln!("{t}");
    #[cfg(windows)]
    if s_oknom {
        okno::chyba(t);
    }
    let _ = s_oknom;
    std::process::exit(1)
}

/// Prvé spustenie: priečinok MERANIA – vo Windows v okne, inde v príkazovom riadku. `None` – používateľ zrušil.
fn opytaj_priecinok(s_oknom: bool) -> Option<PathBuf> {
    let d = predvoleny_priecinok();
    #[cfg(windows)]
    if s_oknom {
        return okno::opytaj_priecinok(&d);
    }
    let _ = s_oknom;
    print!("Priečinok pre výsledky meraní (Enter = {}): ", d.display());
    let _ = std::io::stdout().flush();
    let mut r = String::new();
    let _ = std::io::stdin().lock().read_line(&mut r);
    let r = r.trim().trim_matches('"');
    Some(if r.is_empty() { d } else { PathBuf::from(r) })
}

/// **H350:** nástroj vydania kanála obrazu u používateľa (`sklenik_korene::kanal`) – len na počítači vlastníka:
/// - kľúče (H500 – oba páry, záloha, obnova) robí modul [`kluce`];
/// - `--kanal-vydanie <priečinok KLUCE> <priečinok balíka klic-aarch64> <výstupný priečinok>` overí balík (popis a BLAKE3
///   každého súboru), zapíše `stav-pouzivatel.txt`, dvojitý podpis `stav-pouzivatel.podpis` (overí ho verejnými kľúčmi
///   zostaveným v programe – iným kľúčom podpísané vydanie krabičky odmietnu) a súbory balíka pod menami súborov
///   vydania. Výstupný priečinok sa celý nahrá do vydania `pouzivatel-stabilne` (`docs/kanal-pouzivatel.md`).
///   **H356:** voliteľný 4. argument `stabilny` (predvolené) alebo `skuska` – vydanie `pouzivatel-skuska` pre
///   krabičky s `kanal_pouzivatel=skuska`; obsah aj podpis sú rovnaké, mení sa len značka, kam sa nahrá.
///   **Kontrola 25. 12. 2026:** hotový výstup sa ešte raz prečíta z disku a posúdi presne ako na krabičke
///   ([`over_vydanie_kanala`]); dve cesty balíka s rovnakým menom súboru vydania sú chyba, prázdny súbor upozornenie;
/// - `--kanal-over <priečinok>` posúdi priečinok so súbormi vydania (výstup `--kanal-vydanie`, alebo súbory stiahnuté
///   z vydania na GitHube) tak ako krabička: podpis stavu, kanál, veľkosť a BLAKE3 každého súboru – nič nemení.
fn prikaz_kanala(prikaz: &str, arg: &[String]) -> Result<(), String> {
    prikaz_kanala_s(prikaz, arg, sklenik_korene::kanal::VEREJNY_KLUC, &kluce::SYSTEM)
}

/// **Kontrola vydania kanála nanečisto:** priečinok `von` so súbormi vydania tak, ako ich po nahraní na GitHub
/// uvidí krabička – podpis stavu kľúčom `verejny`, riadok kanála, druh `klic` a každý súbor balíka pod menom súboru
/// vydania (veľkosť a BLAKE3 – tá istá funkcia, ktorou sťahuje krabička: `kanal::stiahni_subory`). Vráti balík zo
/// stavu (`None` – stav nesie len nastavenia na diaľku, H360) a počet nastavení na diaľku.
fn over_vydanie_kanala(
    von: &std::path::Path,
    verejny: &sklenik_korene::kanal::VerejneKluce<'_>,
) -> Result<(Option<sklenik_korene::aktualizacia::Balik>, usize), String> {
    use sklenik_korene::kanal;
    let stav = std::fs::read(von.join(kanal::STAV)).map_err(|e| format!("{}: {e}", kanal::STAV))?;
    let podpis =
        std::fs::read_to_string(von.join(kanal::PODPIS)).map_err(|e| format!("{}: {e}", kanal::PODPIS))?;
    kanal::over(&stav, &podpis, verejny).map_err(|e| format!("podpis stavu kanála ✗ – {e}"))?;
    // riadok kanála a nastavenia na diaľku (aj pre stav len s nastaveniami)
    let nastaveni = kanal::nastavenia_zo_stavu(&stav, Some(&podpis), verejny)?.map_or(0, |n| n.hodnoty.len());
    let text = std::str::from_utf8(&stav).map_err(|_| "stav kanála nie je text".to_string())?;
    if kanal::len_nastavenia(text) {
        return if nastaveni > 0 {
            Ok((None, nastaveni))
        } else {
            Err("stav kanála bez balíka aj nastavení".into())
        };
    }
    let b = kanal::stav_z_textu(text).map_err(|e| format!("stav kanála: {e}"))?;
    if b.druh != "klic" || b.cas == 0 {
        return Err(format!(
            "stav kanála nesie balík {} s časom {} (len klic so známym časom)",
            b.druh, b.cas
        ));
    }
    let mut ziskaj = |meno: &str, najviac: usize| -> Result<Vec<u8>, String> {
        let d = std::fs::read(von.join(meno)).map_err(|e| format!("{meno}: {e}"))?;
        if d.len() > najviac {
            return Err(format!("{meno}: veľkosť {} B, stav hovorí {najviac} B", d.len()));
        }
        Ok(d)
    };
    kanal::stiahni_subory(&b, &mut ziskaj, &mut || true)?;
    Ok((Some(b), nastaveni))
}

/// [`prikaz_kanala`] s verejným kľúčom `verejny`, ktorým sa hotové vydanie overí. Program dáva vždy kľúč kanála
/// zostavený v programe (`kanal::VEREJNY_KLUC` – ten istý majú krabičky); skúšky dávajú verejný kľúč skúšobného
/// páru, ktorý vznikne až za behu skúšky, a náhradnú ochranu súboru `ochrana`.
fn prikaz_kanala_s(
    prikaz: &str,
    arg: &[String],
    verejny: &sklenik_korene::kanal::VerejneKluce<'_>,
    ochrana: &kluce::Ochrana,
) -> Result<(), String> {
    use sklenik_korene::{aktualizacia as balik, kanal};
    use std::path::Path;
    if !verejny.nastavene() {
        return Err(kluce::PROGRAM_BEZ_KLUCOV.into());
    }
    if prikaz == "--kanal-over" {
        let [priecinok] = arg else {
            return Err("použitie: orchidea-zberac --kanal-over <priečinok so súbormi vydania>".into());
        };
        match over_vydanie_kanala(Path::new(priecinok), verejny)? {
            (Some(b), nastaveni) => println!(
                "vydanie kanála v {priecinok} je v poriadku: verzia {} pre {} (čas zostavenia {}), podpis ✓, {} \
                 súborov ({} B) – veľkosť a BLAKE3 ✓, nastavení na diaľku {nastaveni} – krabička so staršou verziou \
                 ho prijme",
                b.verzia,
                b.arch,
                b.cas,
                b.subory.len(),
                b.spolu()
            ),
            (None, nastaveni) => println!(
                "vydanie kanála v {priecinok} je v poriadku: podpis ✓, len nastavenia na diaľku ({nastaveni}) – bez \
                 novej verzie"
            ),
        }
        return Ok(());
    }
    let (tajny, priecinok, von, znacka) = match arg {
        [t, p, v] => (t, p, v, kanal::ZNACKA),
        [t, p, v, k] => match kanal::volba_kanala(k) {
            Some(skuska) => (t, p, v, kanal::znacka(skuska)),
            None => return Err(format!("kanál „{k}“: má byť stabilny alebo skuska")),
        },
        _ => {
            return Err(
                "použitie: orchidea-zberac --kanal-vydanie <priečinok KLUCE> <priečinok balíka> <výstup> \
                        [stabilny|skuska]"
                    .into(),
            );
        }
    };
    let tajne = kluce::nacitaj(Path::new(tajny), ochrana)?;
    let d = Path::new(priecinok);
    let popis =
        std::fs::read_to_string(d.join(balik::POPIS)).map_err(|e| format!("{}: {e}", balik::POPIS))?;
    let b = balik::Balik::z_textu(&popis)?;
    if b.druh != "klic" || b.cas == 0 {
        return Err(format!(
            "balík {}-{} {} (čas {}): kanál berie len druh klic so známym časom",
            b.druh, b.arch, b.verzia, b.cas
        ));
    }
    // H500: krabičky si najvyšší prijatý čas pamätajú – vydanie z budúcnosti by zablokovalo ďalšie vydania
    if b.cas > unix_s() + 24 * 3600 {
        return Err(format!("balík {} má čas zostavenia {} v budúcnosti – nepodpisujem", b.verzia, b.cas));
    }
    let von = Path::new(von);
    if kluce::v_repozitari(von) {
        return Err(format!("{} je v repozitári git – výstup patrí mimo neho", von.display()));
    }
    std::fs::create_dir_all(von).map_err(|e| format!("{}: {e}", von.display()))?;
    // meno súboru vydania nemá priečinky („/“ → „--“): dve rôzne cesty balíka nesmú dať to isté meno
    let mut mena: Vec<String> = Vec::with_capacity(b.subory.len());
    for s in &b.subory {
        let data = std::fs::read(s.cesta.split('/').fold(d.to_path_buf(), |p, k| p.join(k)))
            .map_err(|e| format!("{}: {e}", s.cesta))?;
        if data.len() as u64 != s.velkost || balik::odtlacok(&data) != s.odtlacok {
            return Err(format!("{} nesedí s popisom balíka", s.cesta));
        }
        let meno = kanal::subor_vydania(&b.druh, &b.arch, &s.cesta);
        if let Some(i) = mena.iter().position(|m| *m == meno) {
            return Err(format!(
                "{} a {} by mali vo vydaní rovnaké meno {meno} – jeden treba v balíku premenovať",
                b.subory[i].cesta, s.cesta
            ));
        }
        if data.is_empty() {
            println!(
                "POZOR: {} je prázdny súbor (0 B) – GitHub prázdny súbor do vydania nemusí prijať; po nahraní \
                 skontroluj, že {meno} vo vydaní je",
                s.cesta
            );
        }
        std::fs::write(von.join(&meno), data).map_err(|e| format!("{meno}: {e}"))?;
        mena.push(meno);
    }
    // H360: nastavenia na diaľku zo staršieho stavu vo výstupnom priečinku ostávajú (nová verzia ich nezruší)
    let stav = kanal::stav_z_popisu(&b);
    let stav = match std::fs::read_to_string(von.join(kanal::STAV))
        .ok()
        .and_then(|t| kanal::NastaveniaKanala::z_textu(&t))
    {
        Some(n) => {
            println!(
                "nastavenia na diaľku zo staršieho stavu ostávajú ({} kľúčov, čas {})",
                n.hodnoty.len(),
                n.cas
            );
            kanal::stav_s_nastaveniami(Some(&stav), &n)
        }
        None => stav,
    };
    let podpis = kanal::podpis(&tajne, stav.as_bytes(), &kluce::nahoda()?).ok_or("podpis sa nepodaril")?;
    kanal::over(stav.as_bytes(), &podpis, verejny).map_err(|e| {
        format!("podpis nesedí s verejným kľúčom zostaveným v programe ({e}) – iný tajný kľúč?")
    })?;
    std::fs::write(von.join(kanal::STAV), &stav).map_err(|e| format!("{}: {e}", kanal::STAV))?;
    std::fs::write(von.join(kanal::PODPIS), &podpis).map_err(|e| format!("{}: {e}", kanal::PODPIS))?;
    // kontrola nanečisto: čo je teraz na disku, posúdi sa presne ako na krabičke (podpis, veľkosti, BLAKE3)
    let (overeny, _) = over_vydanie_kanala(von, verejny)
        .map_err(|e| format!("výstup {} neprešiel kontrolou ako na krabičke: {e}", von.display()))?;
    if overeny.as_ref() != Some(&b) {
        return Err(format!("výstup {} nesie iný balík ako {priecinok}", von.display()));
    }
    println!(
        "vydanie kanála {znacka} pripravené v {}: verzia {} ({} súborov + {} + {}) – nahraj ho do vydania so \
         značkou {znacka}",
        von.display(),
        b.verzia,
        b.subory.len(),
        kanal::STAV,
        kanal::PODPIS
    );
    Ok(())
}

/// **H360:** nástroje hlásení z krabičiek mimo LAN – len na počítači vlastníka:
/// - `--kluc-krabicky <koreň 2. oddielu alebo karty>` (H499) prevezme kľúč hlásení z vloženej karty do chráneného
///   priečinka `KLUCE\krabicky` vedľa priečinka meraní ([`hlasenia::prevezmi_kluc`]) a vypíše jednu vetu.
/// - `--rele-zapis` (H501) zapíše krabičky z `KLUCE\krabicky` na vlastné relé hneď ([`rele::prikaz_zapisu`]) – zberač to
///   robí aj sám.
/// - `--kanal-nastavenia <tajný súbor kanála> <súbor nastavení> <výstupný priečinok> [stabilny|skuska]` – podpísané
///   nastavenia na diaľku (frekvencia hlásení a pod., `sklenik_korene::kanal::POVOLENE`) bez novej verzie: keď vo
///   výstupe už je `stav-pouzivatel.txt` (s balíkom), balík ostane a nahradia sa len nastavenia; inak vznikne stav len
///   s nastaveniami. Zapíše `stav-pouzivatel.txt` a `.podpis` (overí verejným kľúčom v programe).
fn prikaz_hlaseni(prikaz: &str, arg: &[String]) -> Result<(), String> {
    use sklenik_korene::kanal;
    use std::path::Path;
    let v_repozitari = |p: &Path| {
        std::fs::canonicalize(p).ok().is_some_and(|p| p.ancestors().any(|a| a.join(".git").exists()))
    };
    if prikaz == "--rele-zapis" {
        let koren = nacitaj_priecinok()
            .ok_or("Priečinok meraní nie je známy – spustite najprv zberač, aby sa nastavil.")?;
        println!("{}", rele::prikaz_zapisu(&mut rele::Https, &koren)?);
        return Ok(());
    }
    if prikaz == "--kluc-krabicky" {
        let [karta] = arg else {
            return Err(
                "použitie: orchidea-zberac --kluc-krabicky <písmeno disku alebo priečinok karty>".into()
            );
        };
        // „E:“ je vo Windows terajší priečinok disku, nie jeho koreň
        let karta = if karta.ends_with(':') { format!("{karta}\\") } else { karta.clone() };
        let koren = nacitaj_priecinok()
            .ok_or("Priečinok meraní nie je známy – spustite najprv zberač, aby sa nastavil.")?;
        let karta = Path::new(&karta);
        println!("{}", hlasenia::prevezmi_kluc(karta, &hlasenia::dalsie_korene(karta), &koren)?);
        return Ok(());
    }
    let (tajny, subor, von, znacka) = match arg {
        [t, s, v] => (t, s, v, kanal::ZNACKA),
        [t, s, v, k] => match kanal::volba_kanala(k) {
            Some(skuska) => (t, s, v, kanal::znacka(skuska)),
            None => return Err(format!("kanál „{k}“: má byť stabilny alebo skuska")),
        },
        _ => {
            return Err("použitie: orchidea-zberac --kanal-nastavenia <priečinok KLUCE> <súbor nastavení> \
                        <výstup> [stabilny|skuska]"
                .into());
        }
    };
    if !kanal::VEREJNY_KLUC.nastavene() {
        return Err(kluce::PROGRAM_BEZ_KLUCOV.into());
    }
    let tajne = kluce::nacitaj(Path::new(tajny), &kluce::SYSTEM)?;
    let hodnoty =
        kanal::nastavenia_zo_suboru(&std::fs::read_to_string(subor).map_err(|e| format!("{subor}: {e}"))?)?;
    let von = Path::new(von);
    if v_repozitari(von) {
        return Err(format!("{} je v repozitári git – výstup patrí mimo neho", von.display()));
    }
    std::fs::create_dir_all(von).map_err(|e| format!("{}: {e}", von.display()))?;
    let teraz = unix_s();
    let stary = std::fs::read_to_string(von.join(kanal::STAV)).ok();
    // čas vydania nastavení len rastie (krabička staršie neprijme)
    let cas = teraz.max(stary.as_deref().and_then(kanal::NastaveniaKanala::z_textu).map_or(0, |n| n.cas + 1));
    over_cas_nastaveni(cas, teraz, aktualizacia::vlastny_cas())?;
    let n = kanal::NastaveniaKanala { cas, hodnoty, odmietnute: Vec::new() };
    let stav = kanal::stav_s_nastaveniami(stary.as_deref(), &n);
    let podpis = kanal::podpis(&tajne, stav.as_bytes(), &kluce::nahoda()?).ok_or("podpis sa nepodaril")?;
    kanal::over(stav.as_bytes(), &podpis, kanal::VEREJNY_KLUC).map_err(|e| {
        format!("podpis nesedí s verejným kľúčom zostaveným v programe ({e}) – iný tajný kľúč?")
    })?;
    std::fs::write(von.join(kanal::STAV), &stav).map_err(|e| format!("{}: {e}", kanal::STAV))?;
    std::fs::write(von.join(kanal::PODPIS), &podpis).map_err(|e| format!("{}: {e}", kanal::PODPIS))?;
    println!(
        "nastavenia kanála {znacka} pripravené v {} ({} kľúčov, čas {cas} = {} UTC{}) – nahraj {} a {} do vydania so \
         značkou {znacka} (nahradia staré). Ak ten dátum nie je dnešný, nenahrávaj – počítač má zlé hodiny.",
        von.display(),
        n.hodnoty.len(),
        sklenik_korene::hlasenia::cas_utc(cas),
        if stary.as_deref().is_some_and(|s| !kanal::len_nastavenia(s)) {
            ", balík zo staršieho stavu ostáva"
        } else {
            ", len nastavenia"
        },
        kanal::STAV,
        kanal::PODPIS
    );
    Ok(())
}

/// **H503:** poistka hodín pri podpise nastavení, ako pri vydaní balíka – krabičky si najvyšší prijatý čas pamätajú,
/// čas z budúcnosti by zablokoval ďalšie nastavenia. `cas` = čas nastavení, `teraz` = hodiny počítača, `zostavenie` =
/// čas zostavenia tohto programu (0 = neznámy). Hodiny, ktoré idú dopredu, sa bez siete zistiť nedajú – preto príkaz
/// vypíše aj dátum.
fn over_cas_nastaveni(cas: u64, teraz: u64, zostavenie: u64) -> Result<(), String> {
    use sklenik_korene::hlasenia::cas_utc;
    if teraz + 24 * 3600 < zostavenie {
        return Err(format!(
            "hodiny počítača ukazujú {} UTC, ale tento program je novší ({} UTC) – oprav dátum; nepodpisujem",
            cas_utc(teraz),
            cas_utc(zostavenie)
        ));
    }
    if cas > teraz + 24 * 3600 {
        return Err(format!(
            "staršie nastavenia vo výstupe majú čas {} UTC, to je v budúcnosti – nepodpisujem",
            cas_utc(cas)
        ));
    }
    Ok(())
}

/// **H335/H484 – brána sťahovania obrázkov servera** (šetriče H240, pozadia H484): čas, okno prednosti domácnosti
/// z `HYFA.TXT` a okná meraní internetu (s pauzou pred a po).
fn brana_obrazkov(z: &Arc<siet::Zberac>) -> Arc<dyn Fn() -> setrice::Brana + Send + Sync> {
    let z = z.clone();
    Arc::new(move || {
        let (n, _) = z.internet.hyfa.nastavenie(&z.sklad.koren, z.server);
        let c = (z.cas)();
        setrice::Brana {
            rok: c.0,
            mesiac: c.1,
            minuta_dna: c.3 * 60 + c.4,
            prednost: n.internet_prednost,
            okna_merani: n
                .merania
                .iter()
                .map(|m| {
                    (
                        (m + 1440 - sklenik_korene::hyfa::PAUZA_PRED_MIN) % 1440,
                        (m + sklenik_korene::hyfa::PAUZA_PO_MIN) % 1440,
                    )
                })
                .collect(),
        }
    })
}

/// **R266 – začiatok behu do denníka:** verzia, priečinok, zoznam zariadení, kľúč domácnosti; H503: odtlačok
/// verejných kľúčov aktualizácií (porovná sa s `VEREJNE-KLUCE.TXT`, aj `--kluce-odtlacok`).
fn zaciatok_dennika(hlas: &dyn Fn(&str), zostavenie: &str, priecinok: &std::path::Path, zariadeni: usize) {
    hlas(&format!(
        "zberač spustený · verzia {}{zostavenie} · priečinok {} · zariadení v zozname {zariadeni} · kľúč domácnosti {}",
        env!("CARGO_PKG_VERSION"),
        priecinok.display(),
        if sklenik_korene::zber::nacitaj_kluc().is_some() { "✓" } else { "chýba" }
    ));
    hlas(&sklenik_korene::kanal::popis_klucov(sklenik_korene::kanal::VEREJNY_KLUC));
}

fn main() {
    let arg: Vec<String> = std::env::args().skip(1).collect();
    vydanie_windows::pripadne(&arg);
    // Windows: zberač s oknom (bez konzoly); príkazy `--balik` a `--server` píšu do príkazového riadka
    let s_oknom = cfg!(windows)
        && !arg.iter().any(|a| {
            [
                "--balik",
                "--server",
                "--media",
                "--domace-podpis",
                "--domace-over",
                "--podpis-vzorky",
                "--kanal-kluce",
                "--kluce-zaloha",
                "--kluce-obnova",
                "--kluce-odtlacok",
                "--kanal-vydanie",
                "--kanal-over",
                "--kanal-nastavenia",
                "--kluc-krabicky",
                "--rele-zapis",
            ]
            .contains(&a.as_str())
        });
    #[cfg(windows)]
    if !s_oknom {
        okno::pripoj_konzolu();
    }
    // R264: zostavenie balíka aktualizácie (CI)
    if arg.first().map(String::as_str) == Some("--balik") {
        let [_, priecinok, druh, arch, verzia, cas] = &arg[..] else {
            eprintln!("použitie: orchidea-zberac --balik <priečinok> <druh> <procesor> <verzia> <čas>");
            std::process::exit(1);
        };
        match sklenik_korene::aktualizacia::zbal_priecinok(
            std::path::Path::new(priecinok),
            druh,
            arch,
            verzia,
            cas.parse().unwrap_or(0),
        ) {
            Ok(b) => {
                print!("{}", b.do_textu());
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("balík sa nepodarilo zostaviť: {e}");
                std::process::exit(1);
            }
        }
    }
    // H500: tajné kľúče vydavateľa – tvorba, záloha na USB, obnova (len počítač vlastníka)
    if let Some(prikaz @ ("--kanal-kluce" | "--kluce-zaloha" | "--kluce-obnova" | "--kluce-odtlacok")) =
        arg.first().map(String::as_str)
    {
        std::process::exit(match kluce::prikaz(prikaz, &arg[1..], cas()) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("CHYBA: {e}");
                1
            }
        });
    }
    // H505: podpis balíkov pre domáce krabičky, server a PC a jeho kontrola (len počítač vlastníka)
    if let Some(prikaz @ ("--domace-podpis" | "--domace-over" | "--podpis-vzorky")) =
        arg.first().map(String::as_str)
    {
        std::process::exit(match domace::prikaz(prikaz, &arg[1..]) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }
    // H350: kanál obrazu u používateľa – príprava podpísaného vydania a jeho kontrola (len počítač vlastníka)
    if let Some(prikaz @ ("--kanal-vydanie" | "--kanal-over")) = arg.first().map(String::as_str) {
        std::process::exit(match prikaz_kanala(prikaz, &arg[1..]) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }
    // H360, H499: kľúč hlásení krabičky z karty a podpísané nastavenia na diaľku (len počítač vlastníka)
    if let Some(prikaz @ ("--kluc-krabicky" | "--rele-zapis" | "--kanal-nastavenia")) =
        arg.first().map(String::as_str)
    {
        std::process::exit(match prikaz_hlaseni(prikaz, &arg[1..]) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }
    // A18 (4. 12. 2026): zoznam skúšobných médií pre balík aktualizácie (CI) – médiá sú mimo balíka
    if arg.first().map(String::as_str) == Some("--media") {
        let [_, priecinok] = &arg[..] else {
            eprintln!("použitie: orchidea-zberac --media <priečinok médií>");
            std::process::exit(1);
        };
        match sklenik_korene::media::zostav(std::path::Path::new(priecinok)) {
            Ok(z) => {
                print!("{}", z.do_textu());
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("zoznam médií sa nepodarilo zostaviť: {e}");
                std::process::exit(1);
            }
        }
    }
    // fáza 3: zostava „Výsledky meraní“ do CSV, XLSX, DOCX, HTML alebo PDF (z priečinka MERANIA sa len číta)
    if arg.first().map(String::as_str) == Some("--export") {
        #[cfg(windows)]
        okno::pripoj_konzolu();
        std::process::exit(export::prikaz(&arg[1..]));
    }
    let mut n = siet::Nastavenie::default();
    let mut priecinok = None;
    let mut spustanie = true;
    let mut server = false;
    let mut skryte = false;
    let mut i = 0;
    while i < arg.len() {
        match arg[i].as_str() {
            "--priecinok" if i + 1 < arg.len() => {
                priecinok = Some(PathBuf::from(&arg[i + 1]));
                i += 1;
            }
            "--bez-spustania" => spustanie = false,
            // spustenie po prihlásení (Windows): len ikona v oblasti oznámení
            "--skryte" => skryte = true,
            // A11: server zberača (RPi č. 7 – spúšťa ho správca systému s priečinkom na karte)
            "--server" => {
                server = true;
                spustanie = false;
            }
            "--adresa" if i + 1 < arg.len() => {
                n.adresa = arg[i + 1].parse().unwrap_or(n.adresa);
                i += 1;
            }
            "--porty" if i + 2 < arg.len() => {
                n.port_hladania = arg[i + 1].parse().unwrap_or(n.port_hladania);
                n.port_prenosu = arg[i + 2].parse().unwrap_or(n.port_prenosu);
                i += 2;
            }
            ine => koniec_s_chybou(
                s_oknom,
                &format!("neznámy príkaz „{ine}“ – pozri orchidea-zberac --priecinok <cesta>"),
            ),
        }
        i += 1;
    }
    // R253: aj odtlačok zostavenia (commit z GitHub Actions), aby bolo vidno, ktorý zberač beží
    let zostavenie =
        option_env!("GITHUB_SHA").map(|c| format!(" · {}", &c[..c.len().min(7)])).unwrap_or_default();
    println!("ORCHIDEA – zberač meraní (LOVEC ZBERAČ) · verzia {}{zostavenie}", env!("CARGO_PKG_VERSION"));
    // druhé spustenie (dvojklik, keď zberač už beží): len ukáže okno bežiaceho zberača. Nový zberač po inštalácii
    // (R272) sa spúšťa až po skončení starého; nástupca samoaktualizácie (F3) okno nehľadá.
    #[cfg(windows)]
    if s_oknom && std::env::var_os(aktualizacia::NASLEDNIK).is_none() && okno::ukaz_beziaci() {
        std::process::exit(0);
    }
    let prvy = nacitaj_priecinok().is_none();
    let priecinok = match priecinok.or_else(nacitaj_priecinok) {
        Some(p) => p,
        None => opytaj_priecinok(s_oknom).unwrap_or_else(|| std::process::exit(0)),
    };
    if let Err(e) = uloz_priecinok(&priecinok) {
        eprintln!("nastavenie sa nepodarilo uložiť: {e}");
    }
    let ponuky = aktualizacia::Ponuky::novy(&priecinok);
    // H327: len server smie pri zlučovaní zdvojených priečinkov odstrániť rovnaké kópie
    let sklad = match sklad::Sklad::pre(&priecinok, server) {
        Ok(s) => s,
        Err(e) => koniec_s_chybou(s_oknom, &format!("priečinok {} sa nedá použiť: {e}", priecinok.display())),
    };
    if spustanie {
        // Windows: príkaz spúšťania po prihlásení sa zapíše pri každom štarte, keď chýba alebo ukazuje na iný
        // zberač (R264 – nový zberač z iného miesta). 3. 12. 2026 v priečinku Po spustení chýbal a vlastník musel
        // zberač po zapnutí PC zapínať ručne. Kto spúšťanie nechce, spustí zberač s `--bez-spustania`.
        let chybal = subor_spustania().is_some_and(|p| !p.exists());
        match zapni_spustanie() {
            Some(p) if prvy || chybal => {
                println!("Zberač sa odteraz spustí sám po prihlásení ({}).", p.display())
            }
            Some(_) => {}
            None if cfg!(windows) => println!("Spúšťanie po prihlásení sa nepodarilo zapnúť."),
            None => {}
        }
    }
    println!("Priečinok MERANIA: {}", priecinok.display());
    // R254: zoznam zariadení (HERBÁR) – stále čísla podľa MAC adresy
    println!("Zoznam zariadení ({}):", zoznam::SUBOR);
    let z_zoznam = sklad.zoznam.polozky().len();
    for z in sklad.zoznam.polozky() {
        println!("  {:>2}  {}  {}", z.cislo, z.mac, z.nazov);
    }
    match sklenik_korene::zber::nacitaj_kluc() {
        Some(_) => println!("Kľúč domácnosti: ✓"),
        None => {
            println!("Kľúč domácnosti ešte nie je – vznikne pri prvom zápise karty v ORCHIDEA Zapisovači.")
        }
    }
    let hlas = Arc::new(hlasatel(Some(priecinok.join(DENNIK))));
    zaciatok_dennika(&*hlas, &zostavenie, &priecinok, z_zoznam);
    let z = Arc::new(siet::Zberac {
        sklad,
        ponuky,
        kluc: Box::new(sklenik_korene::zber::nacitaj_kluc),
        cas,
        hlas: Box::new({
            let h = hlas.clone();
            move |t: &str| h(t)
        }),
        server,
        // A11 (4. 12. 2026): PC po štarte krabičkám neodpovedá, kým nevie, či beží server – inak by si krabičku pri
        // súčasnom reštarte PC a servera mohol „ukradnúť“ (06 RPi 5, 4. 12. 00:14); odpovedať začne až po 3
        // neúspešných hľadaniach servera (ako pri výpadku servera)
        server_nazive: std::sync::atomic::AtomicBool::new(!server),
        spojenia: Default::default(),
        // H17: nastavenie služby sledovania pozretého – priečinok nastavenia ORCHIDEA (PC %APPDATA%\ORCHIDEA, server
        // /run/orchidea-zberac v pamäti), nikdy priečinok MERANIA
        sledovanie: sledovanie::subor(),
        domov: Default::default(),
        tematicke: Default::default(),
        internet: Default::default(),
        nonce: Default::default(),
    });
    // A3 (2. 12.): server sleduje od štartu aj krabičky známe zo skladu (priečinok „NN …“), posledný čas z denníka
    if z.server {
        let dennik = std::fs::read(z.sklad.koren.join(DENNIK))
            .map(|b| String::from_utf8_lossy(&b[b.len().saturating_sub(4 << 20)..]).to_string())
            .unwrap_or_default();
        let c = (z.cas)();
        let teraz = std::time::Instant::now();
        for e in std::fs::read_dir(&z.sklad.koren).into_iter().flatten().flatten() {
            let meno = e.file_name().to_string_lossy().to_string();
            let cislo = meno
                .as_bytes()
                .get(..3)
                .is_some_and(|b| b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[2] == b' ');
            if !cislo || !e.path().is_dir() {
                continue;
            }
            // A 3. 12. 2026: plná karta pred výmenou servera ostáva – balík, ktorý sa nezmestí, sa neponúka
            if let Some(b) = aktualizacia::plna_karta_v_denniku(&dennik, &meno) {
                z.ponuky.plna_karta(&meno, b);
            }
            match spojenia::posledny_cas_v_denniku(&dennik, &meno) {
                Some((kedy, hlasena)) => {
                    let min = spojenia::minut_od(&kedy, (c.0, c.1, c.2, c.3, c.4)).unwrap_or(0).max(0) as u64;
                    z.spojenia.ocakavaj(
                        &meno,
                        teraz,
                        std::time::Duration::from_secs(min * 60),
                        &kedy,
                        hlasena,
                    );
                    // A3b: plánovaný reštart ohlásený pred výmenou servera ostáva ohlásený
                    if let Some(r) = spojenia::neukonceny_restart_v_denniku(&dennik, &meno) {
                        let min =
                            spojenia::minut_od(&r, (c.0, c.1, c.2, c.3, c.4)).unwrap_or(0).max(0) as u64;
                        let kedy =
                            teraz.checked_sub(std::time::Duration::from_secs(min * 60)).unwrap_or(teraz);
                        z.spojenia.ohlaseny_restart(&meno, kedy);
                    }
                }
                None => z.spojenia.ocakavaj(
                    &meno,
                    teraz,
                    std::time::Duration::ZERO,
                    "pred štartom zberača",
                    false,
                ),
            }
        }
    }
    // A3: správy o spojení – raz za minútu ohlási krabičku, ktorá sa neozvala 30 min (každú raz)
    {
        let (z, hlas) = (z.clone(), hlas.clone());
        let _ = std::thread::Builder::new().name("spojenia".into()).spawn(move || {
            // stav spojení pre okno na PC (_spojenia.txt): posledný zapísaný text a kedy
            let mut stav: Option<(String, std::time::Instant)> = None;
            loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
                let teraz = std::time::Instant::now();
                if !z.server && z.server_nazive.load(std::sync::atomic::Ordering::Relaxed) {
                    z.spojenia.posun_vsetky(teraz);
                    continue;
                }
                // H301, H308: denný súhrn robota a Hýfy za dni pred dneškom (raz – existujúci sa neprepíše)
                for den in robot::dokonci_suhrny(&z.sklad.koren, &robot::den((z.cas)())) {
                    hlas(&format!(
                        "Hýfa/robot (H301, H308): denný súhrn {den} zapísaný (HYFA_SUHRN_/ROBOT_SUHRN_)"
                    ));
                }
                // H306: krabička, ktorá mlčí, kým ostatné sú v sieti → súhrn chýb (CHYBY_*)
                let (ticho_teraz, sledovane) = z.spojenia.ticho(teraz, spojenia::TICHO);
                for t in z.spojenia.chybajuce(teraz, spojenia::TICHO) {
                    let _ = z.sklad.zapis_do_prehladu(&format!("{} · {t}", sklad::cas_text((z.cas)())));
                    let _ = chyby::spojenie(&z.sklad.koren, (z.cas)(), &t, ticho_teraz.len() < sledovane);
                    hlas(&t);
                }
                if z.server {
                    let (ticho, sledovanych) = z.spojenia.ticho(teraz, spojenia::TICHO);
                    let p = spojenia::popis(&ticho, sledovanych);
                    if stav.as_ref().is_none_or(|(s, kedy)| *s != p || kedy.elapsed() >= spojenia::OBNOVA) {
                        let riadok = format!("{} · {p}\r\n", sklad::cas_text((z.cas)()));
                        let zapisane = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(z.sklad.koren.join(spojenia::SUBOR))
                            .and_then(|mut f| std::io::Write::write_all(&mut f, riadok.as_bytes()));
                        if zapisane.is_ok() {
                            stav = Some((p, teraz));
                        }
                    }
                }
            }
        });
    }
    // H360: hlásenia z krabičiek mimo LAN – server sťahuje z relé (zašifrované), PC číta kľúčmi krabičiek
    {
        let h = hlas.clone();
        let h: std::sync::Arc<dyn Fn(&str) + Send + Sync> = std::sync::Arc::new(move |t: &str| h(t));
        if server {
            hlasenia::spusti_server(z.sklad.koren.clone(), h);
        } else {
            let z2 = z.clone();
            let prehlad = move |t: &str| {
                let _ = z2.sklad.zapis_do_prehladu(&format!("{} · {t}", sklad::cas_text((z2.cas)())));
            };
            hlasenia::spusti_pc(z.sklad.koren.clone(), h, std::sync::Arc::new(prehlad));
            cfg!(windows).then(|| skripty::po_starte(&z.sklad.koren)).flatten().iter().for_each(|t| hlas(t));
        }
    }
    if server {
        hlas(&format!(
            "rola: server zberača (A11) – odpovedá krabičkám aj záložnému zberaču na PC · priečinok {}",
            priecinok.display()
        ));
    } else {
        // A11: záložný zberač (zrkadlo) na PC hľadá server; kým beží, krabičkám neodpovedá a priečinok si s ním synchronizuje
        let z = z.clone();
        let hlas = hlas.clone();
        let port = n.port_hladania;
        let _ = std::thread::Builder::new().name("synchronizacia".into()).spawn(move || {
            let mut nonce = synchronizacia::Nonce::default();
            let mut neuspechy = 0u32;
            let mut chyba_prevzatia = String::new();
            let mut prevzatie = synchronizacia::Prevzatie::default();
            let mut chyba_sledovania = String::new();
            let mut chyba_domova = String::new();
            let mut chyba_tematickych = String::new();
            let mut chyba_krajin = String::new();
            let mut chyba_hyfy = String::new();
            let mut chyba_rozvrhu = String::new();
            // ohlásený stav (None = po štarte ešte nič) – riadok do denníka len pri zmene
            let mut ohlasene: Option<bool> = None;
            loop {
                match synchronizacia::najdi_server(&synchronizacia::ciele_hladania(port), std::time::Duration::from_secs(3)) {
                    Some(adresa) => {
                        neuspechy = 0;
                        z.server_nazive.store(true, std::sync::atomic::Ordering::Relaxed);
                        // H306: PC ohlasuje serveru svoje meranie internetu (merania sa neprekrývajú)
                        z.internet.server_najdeny(Some(adresa));
                        if ohlasene != Some(true) {
                            ohlasene = Some(true);
                            hlas(&format!("server zberača beží ({adresa}) – PC je záložný zberač (zrkadlo), krabičkám odpovedá server"));
                        }
                        if let Some(kluc) = (z.kluc)() {
                            let mut sv = synchronizacia::SietovyServer { adresa, kluc, nonce };
                            // R272: počas prenosu sa zberač nevymení
                            aktualizacia::synchronizacia_bezi(true);
                            match synchronizacia::synchronizuj(&mut sv, &z.sklad.koren) {
                                Ok(v) if v.stiahnute_b + v.nahrate_b > 0 || !v.konflikty.is_empty() => hlas(&format!(
                                    "synchronizácia so serverom: stiahnuté {} kB, nahraté {} kB, súborov {}{}",
                                    v.stiahnute_b.div_ceil(1024),
                                    v.nahrate_b.div_ceil(1024),
                                    v.suborov,
                                    v.konflikty.iter().map(|k| format!(" · {k}")).collect::<String>()
                                )),
                                Ok(_) => {}
                                Err(e) => hlas(&format!("synchronizácia so serverom zlyhala: {e}")),
                            }
                            // H484: pozadia šetriča – čo server zmazal, zmaže aj PC; riadok s počtom a veľkosťou
                            pozadia_tmdb::po_synchronizacii(&z.sklad.koren, &*hlas);
                            // H17: nastavenie služby sledovania pozretého z okna – serveru len novšia verzia (do
                            // denníka len verzia a stav, rovnaká chyba len raz)
                            if let Some(p) = z.sledovanie.as_deref() {
                                match sledovanie::posli_serveru(&mut sv, p) {
                                    Ok(Some(popis)) => {
                                        chyba_sledovania.clear();
                                        hlas(&format!(
                                            "služba sledovania pozretého: nastavenie odovzdané serveru ({popis})"
                                        ))
                                    }
                                    Ok(None) => chyba_sledovania.clear(),
                                    Err(e) if e != chyba_sledovania => {
                                        hlas(&format!("služba sledovania pozretého: {e}"));
                                        chyba_sledovania = e;
                                    }
                                    Err(_) => {}
                                }
                            }
                            // H162: balík `_domov` (meno a ikona dlaždíc S2 a S3) – serveru len pri inom odtlačku (do
                            // denníka len áno/nie a rozmer ikony, rovnaká chyba len raz)
                            match z.domov.posli_serveru(&mut sv, &z.sklad.koren) {
                                Ok(Some(a)) => {
                                    chyba_domova.clear();
                                    hlas(&format!(
                                        "domov: balík _domov odovzdaný serveru ({}, odtlačok {})",
                                        a.popis,
                                        sklenik_korene::domov::kratky(&a.odtlacok)
                                    ))
                                }
                                Ok(None) => chyba_domova.clear(),
                                Err(e) if e != chyba_domova => {
                                    hlas(&format!("domov: {e}"));
                                    chyba_domova = e;
                                }
                                Err(_) => {}
                            }
                            // H206: pravidlá tematických zoznamov S3 – samostatne od balíka `_domov` (do denníka len
                            // veľkosť a odtlačok; starý server: raz a ďalší pokus o hodinu); odmietnutý súbor raz
                            if let Some(r) = z.tematicke.nove_odmietnutie(&z.sklad.koren) {
                                hlas(&r);
                            }
                            match z.tematicke.posli_serveru(&mut sv, &z.sklad.koren) {
                                Ok(Some(a)) => {
                                    chyba_tematickych.clear();
                                    hlas(&format!(
                                        "tematické zoznamy: pravidlá odovzdané serveru ({}, odtlačok {})",
                                        a.popis,
                                        sklenik_korene::domov::kratky(&a.odtlacok)
                                    ))
                                }
                                Ok(None) => {}
                                Err(e) if e != chyba_tematickych => {
                                    hlas(&format!("tematické zoznamy: {e}"));
                                    chyba_tematickych = e;
                                }
                                Err(_) => {}
                            }
                            // H306: HYFA.TXT vedľa priečinka meraní – serveru len pri inom odtlačku (rovnaká chyba raz)
                            match z.internet.hyfa.posli_serveru(&mut sv, &z.sklad.koren) {
                                Ok(Some(popis)) => {
                                    chyba_hyfy.clear();
                                    hlas(&format!("HYFA.TXT odovzdaný serveru ({popis}) – krabičky ho dostanú do 2 min (H306)"))
                                }
                                Ok(None) => {}
                                Err(e) if e != chyba_hyfy => {
                                    hlas(&format!("HYFA.TXT: {e}"));
                                    chyba_hyfy = e;
                                }
                                Err(_) => {}
                            }
                            // H335: ROZVRH.TXT vedľa HYFA.TXT – serveru len pri inom odtlačku (rovnaká chyba raz)
                            if let Some(t) = rozvrh::ROZVRH.nove_hlasenie(&z.sklad.koren, false) {
                                hlas(&t);
                            }
                            match rozvrh::ROZVRH.posli_serveru(&mut sv, &z.sklad.koren) {
                                Ok(Some(popis)) => {
                                    chyba_rozvrhu.clear();
                                    hlas(&format!("ROZVRH.TXT odovzdaný serveru ({popis}) – H335"))
                                }
                                Ok(None) => {}
                                Err(e) if e != chyba_rozvrhu => {
                                    hlas(&format!("ROZVRH.TXT: {e}"));
                                    chyba_rozvrhu = e;
                                }
                                Err(_) => {}
                            }
                            // H217: nastavenie krajín pôvodu (%APPDATA%\ORCHIDEA\KLUCE-ZBERACA.TXT, mimo priečinka meraní – token TMDB,
                            // krajiny_wikidata) – serveru len pri inom odtlačku; do denníka nikdy token
                            if let Some(p) = krajiny::subor_pc() {
                                match krajiny::posli_serveru(&mut sv, &p) {
                                    Ok(Some(popis)) => {
                                        chyba_krajin.clear();
                                        hlas(&format!(
                                            "krajiny pôvodu: nastavenie {} odovzdané serveru ({popis})",
                                            krajiny::SUBOR_NASTAVENIA
                                        ))
                                    }
                                    Ok(None) => chyba_krajin.clear(),
                                    Err(e) if e != chyba_krajin => {
                                        hlas(&format!("krajiny pôvodu: {e}"));
                                        chyba_krajin = e;
                                    }
                                    Err(_) => {}
                                }
                            }
                            // R272: novú verziu zberača pre Windows si PC prevezme zo servera (inštalácia sama – H25,
                            // kliknutím v okne alebo pri ďalšom spustení)
                            if cfg!(windows) {
                                let vlastna = (aktualizacia::vlastna_arch(), aktualizacia::vlastna_verzia());
                                match synchronizacia::prevezmi_zberac(
                                    &mut sv,
                                    &z.sklad.koren,
                                    &aktualizacia::tento_zberac(&vlastna),
                                    &mut prevzatie,
                                ) {
                                    Ok(Some(v)) => {
                                        chyba_prevzatia.clear();
                                        hlas(&format!(
                                            "nová verzia zberača {v} prevzatá zo servera a overená – nainštaluje sa sama, keď nebudete pracovať s počítačom (najneskôr o 6 h), alebo kliknutím v okne"
                                        ))
                                    }
                                    Ok(None) => chyba_prevzatia.clear(),
                                    Err(e) if e != chyba_prevzatia => {
                                        hlas(&format!("nová verzia zberača sa zo servera neprevzala: {e}"));
                                        chyba_prevzatia = e;
                                    }
                                    Err(_) => {}
                                }
                            }
                            aktualizacia::synchronizacia_bezi(false);
                            nonce = sv.nonce;
                        }
                    }
                    None => {
                        neuspechy += 1;
                        z.internet.server_najdeny(None);
                        if neuspechy >= 3 && ohlasene != Some(false) {
                            z.server_nazive.store(false, std::sync::atomic::Ordering::Relaxed);
                            hlas(if ohlasene.is_none() {
                                "server zberača sa po štarte nenašiel – krabičkám odpovedá PC"
                            } else {
                                "server zberača neodpovedá – krabičkám odpovedá znova PC"
                            });
                            ohlasene = Some(false);
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        });
    }
    let hlas_sieti = hlas.clone();
    // H306: merač internetu (server v čase merania, PC o minútu neskôr, ak je zapnuté) a súhrny chýb
    internet::spusti(z.clone(), hlas.clone());
    // R264 (F3): zberač sa sám vymení za novší z _aktualizacia (kontrola pri štarte a každú minútu)
    {
        let z = z.clone();
        let _ = std::thread::Builder::new().name("samoaktualizacia".into()).spawn(move || {
            let mut posledne = String::new();
            let mut pri_starte = true;
            // H25: verzia, ktorej automatická inštalácia zlyhala – znova sa sama neskúša (kliknutie a štart áno)
            let mut zlyhala: Option<String> = None;
            loop {
                // kontrolovať častejšie (každých 5 s) – čaká sa už len na bezpečnú chvíľu
                let mut skoro = false;
                // R272 (Windows): nová verzia sa nainštaluje po kliknutí v okne alebo pri štarte – len v bezpečnej
                // chvíli (nebeží synchronizácia, krabičky 30 s mlčia); inak počká a skúsi o 5 s.
                // H25: bez kliknutia sa nainštaluje sama, keď vlastník nepracuje s počítačom (najneskôr o 6 h) –
                // dve kontroly 6 s po sebe (medzi nimi okno odoberie ikonu pri hodinách)
                let verzia = if cfg!(windows) { aktualizacia::pripravena_verzia(&z.ponuky) } else { None };
                let teraz = aktualizacia::teraz();
                if let Some(od) = aktualizacia::pripravena_od(verzia.as_deref(), teraz)
                    && let Some(verzia) = verzia
                {
                    if pri_starte && !aktualizacia::ziadost_instalacie() {
                        aktualizacia::ziadaj_pri_starte();
                    }
                    if aktualizacia::ziadost_instalacie() && !aktualizacia::automaticka_caka() {
                        if aktualizacia::bezpecna_chvila()
                            && let Err(e) = aktualizacia::nainstaluj(&z.ponuky, &*hlas, None)
                        {
                            hlas(&format!("aktualizácia zberača: {e}"));
                        }
                    } else if zlyhala.as_deref() != Some(verzia.as_str()) {
                        let necinnost = aktualizacia::necinnost_s();
                        let dialog = aktualizacia::dialog_otvoreny();
                        let mozno = |bezpecna: bool| {
                            aktualizacia::cas_na_automaticku_instalaciu(
                                od, teraz, necinnost, dialog, bezpecna,
                            )
                        };
                        let dovod = aktualizacia::dovod_automatickej(necinnost);
                        if !mozno(aktualizacia::bezpecna_chvila()) {
                            aktualizacia::zrus_automaticku();
                        } else if !aktualizacia::automaticka_caka() {
                            aktualizacia::ziadaj_automaticky(&dovod);
                        } else if let Err(e) = aktualizacia::nainstaluj(&z.ponuky, &*hlas, Some(&dovod)) {
                            hlas(&format!("aktualizácia zberača (automatická): {e}"));
                            aktualizacia::zrus_automaticku();
                            zlyhala = Some(verzia.clone());
                        }
                        skoro = mozno(true);
                    }
                }
                pri_starte = false;
                if let Some(t) = aktualizacia::vymen_sa(&z.ponuky, &*hlas)
                    && t != posledne
                {
                    hlas(&t);
                    posledne = t;
                }
                // R265: Zapisovač (a ďalšie programy balíka) vedľa zberača vždy aktuálny
                for t in aktualizacia::obnov_pomocne(&z.ponuky) {
                    hlas(&t);
                }
                let cakaj = if aktualizacia::automaticka_caka() {
                    6
                } else if aktualizacia::ziadost_instalacie() || skoro {
                    5
                } else {
                    60
                };
                std::thread::sleep(std::time::Duration::from_secs(cakaj));
            }
        });
    }
    // A11: nové vydania z GitHubu si zberač stiahne sám (len sťahuje, nič neodosiela – vlastník 28. 11. 2026)
    // A272: obrazy kariet (oficiálny S3) z vydaní GitHub do OBRAZY\ vedľa priečinka meraní – len PC (Windows),
    // server 07 má málo miesta; vlastník 16. 12. 2026 07:54 „Začneme najprv 1“
    if cfg!(windows) && std::env::var_os("ORCHIDEA_BEZ_GITHUBU").is_none() {
        obrazy::spusti(priecinok.clone(), hlas_sieti.clone());
    }
    if std::env::var_os("ORCHIDEA_BEZ_GITHUBU").is_none() && !stahovanie::vydania().is_empty() {
        stahovanie::spusti(priecinok.clone(), hlas_sieti.clone());
        // R276: počasie pre Prehľad okna – pýta sa len server zberača (jediný bod do internetu), PC ho dostane
        // synchronizáciou
        if !cfg!(windows) {
            pocasie::spusti(priecinok.clone(), hlas_sieti.clone());
        }
        // H217: krajina pôvodu titulov – hľadá len server zberača (Wikidata, TMDB s tokenom vlastníka), len čísla
        // titulov; zberač na PC von nič neposiela
        if server && !cfg!(windows) {
            krajiny::spusti(priecinok.clone(), z.sledovanie.clone(), hlas_sieti.clone());
            // H430 (D): týždenný zoznam rádií LÝRY – raz týždenne v pokoji (Radio Browser bez kliknutí a hlasov,
            // sonda staníc), krabičky ho dostanú len v domácej sieti
            radia::spusti(priecinok.clone(), hlas_sieti.clone());
            // H240: fotky šetričov z Wikimedia Commons – sťahuje len server (zdieľaný priečinok vlastníka ich
            // dostane synchronizáciou; nič sa nemaže)
            // H335: čas (mimo okna domácnosti a meraní internetu), zdroje a mesačný strop zbierky podľa ROZVRH.TXT
            let brana = brana_obrazkov(&z);
            setrice::spusti_stahovanie(priecinok.clone(), hlas_sieti.clone(), brana.clone());
            // H484: pozadia šetriča Filmy z TMDB – len server, najnovšie tituly najprv, šetrne; PC synchronizáciou
            pozadia_tmdb::spusti(priecinok.clone(), z.sledovanie.clone(), hlas_sieti.clone(), brana);
        }
    }
    // H240: balíky zip šetričov – každý zberač zo svojich obrázkov (na PC v zdieľanom priečinku `_setrice\balicky\`)
    setrice::spusti_balicky(priecinok.clone(), hlas_sieti.clone());
    match aktualizacia::vlastny_cas() {
        0 => {}
        c => println!(
            "Aktualizácie (R264): krabičky aj zberač z priečinka {}\\ (zostavenie {c})",
            aktualizacia::PRIECINOK
        ),
    }
    #[cfg(windows)]
    let z_okno = z.clone();
    match siet::spusti(z, &n) {
        Ok((h, p)) => {
            println!(
                "Čakám na krabičky v miestnej sieti (hľadanie UDP {h}, prenos TCP {p}). Okno môžete minimalizovať."
            );
            hlas_sieti(&format!("čakám na krabičky (hľadanie UDP {h}, prenos TCP {p}) · denník {DENNIK}"));
        }
        Err(e) => {
            hlas_sieti(&format!("zberač sa nespustil: {e} (beží už iný zberač?)"));
            std::thread::sleep(std::time::Duration::from_secs(if s_oknom { 1 } else { 5 }));
            koniec_s_chybou(
                s_oknom,
                &format!(
                    "Zberač meraní sa nespustil: {e}.\n\nBeží už iný zberač (napríklad starší v čiernom okne)? Zatvorte \
                     ho a spustite tento znova."
                ),
            );
        }
    }
    // Windows: okno v hlavnom vlákne; zberač beží ďalej vo vláknach (krížik okno len skryje)
    #[cfg(windows)]
    if s_oknom {
        let u = okno::Udaje {
            koren: priecinok.clone(),
            nazov: format!(
                "ORCHIDEA – zberač meraní · verzia {}",
                prehlad::vlastna_verzia_pre_cloveka(
                    &aktualizacia::vlastna_verzia(),
                    aktualizacia::vlastny_cas()
                )
            ),
            zberac: z_okno,
            skryte,
        };
        match okno::spusti(u) {
            Some(kod) => {
                hlas_sieti("zberač ukončený z okna (Ukončiť zberač…)");
                // riadok ešte do denníka (vlákno hlásateľa)
                std::thread::sleep(std::time::Duration::from_millis(300));
                std::process::exit(kod);
            }
            None => hlas_sieti("okno zberača sa nepodarilo otvoriť – zberač beží ďalej bez okna"),
        }
    }
    let _ = skryte;
    loop {
        std::thread::park();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use sklenik_korene::zber::{self, Sprava};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
    use std::time::Duration;

    /// Zberač na slučke: IPv6, kde nie je, IPv4 (kontajnery bez IPv6). Vráti (adresa, porty) alebo None.
    fn na_slucke(z: Arc<siet::Zberac>) -> Option<(IpAddr, u16, u16)> {
        for a in [IpAddr::V6(Ipv6Addr::LOCALHOST), IpAddr::V4(Ipv4Addr::LOCALHOST)] {
            let n = siet::Nastavenie { port_hladania: 0, port_prenosu: 0, adresa: a };
            if let Ok((h, p)) = siet::spusti(z.clone(), &n) {
                return Some((a, h, p));
            }
        }
        None
    }

    /// H327: ďalšie číslo správy (nonce) skúšobnej krabičky – ako v prevádzke sa žiadne neopakuje.
    fn dalsie_cislo(pocitadlo: &std::cell::Cell<u32>) -> [u8; 12] {
        pocitadlo.set(pocitadlo.get() + 1);
        let mut n = [3u8; 12];
        n[..4].copy_from_slice(&pocitadlo.get().to_le_bytes());
        n
    }

    /// Dočasný priečinok skúšky – vo WebAssembly (WASI) v pracovnom priečinku (temp_dir a process::id tam nie sú).
    fn docasny(meno: &str) -> std::path::PathBuf {
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = zaklad.join(format!("orchidea-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// H162: balík `_domov` PC → server → krabička na slučke (kľúč domácnosti): synchronizácia `_domov` neprenáša
    /// (na PC nič nepribudne), PC pošle balík, krabička ho dostane celý len pri inom odtlačku; server po reštarte
    /// (bez PC) dáva posledný; cudzí kľúč nič nevydá; PC bez servera dáva balík krabičke priamo.
    /// **H503:** poistka hodín pri podpise nastavení – hodiny pozadu za programom, nastavenia z budúcnosti; deň rezervy.
    #[test]
    fn h503_poistka_hodin_nastaveni() {
        const DEN: u64 = 24 * 3600;
        let teraz = 1_798_761_600; // 2027-01-01 00:00 UTC
        assert!(over_cas_nastaveni(teraz, teraz, teraz - 5 * DEN).is_ok());
        assert!(over_cas_nastaveni(teraz + DEN, teraz, teraz + DEN).is_ok());
        assert!(over_cas_nastaveni(teraz, teraz, 0).is_ok(), "neznámy čas zostavenia");
        let e = over_cas_nastaveni(teraz + DEN + 1, teraz, 0).unwrap_err();
        assert!(e.contains("v budúcnosti") && e.contains("2027-01-02 00:00:01"), "{e}");
        let e = over_cas_nastaveni(teraz, teraz, teraz + DEN + 1).unwrap_err();
        assert!(e.contains("oprav dátum") && e.contains("2027-01-01"), "{e}");
    }

    #[test]
    fn h162_domov_pc_server_krabicka_cez_slucku() {
        use sklenik_korene::domov as kd;
        let (ds, dp) = (docasny("domov-server"), docasny("domov-pc"));
        let kluc = [7u8; 32];
        let novy_zberac = |koren: &std::path::Path, server: bool| {
            Arc::new(siet::Zberac {
                sklad: sklad::Sklad::novy(koren).unwrap(),
                ponuky: aktualizacia::Ponuky::novy(koren),
                kluc: Box::new(move || Some(kluc)),
                cas: || (2026, 12, 9, 15, 0, 0),
                hlas: Box::new(|_| {}),
                server,
                server_nazive: Default::default(),
                spojenia: Default::default(),
                sledovanie: None,
                domov: Default::default(),
                tematicke: Default::default(),
                internet: Default::default(),
                nonce: Default::default(),
            })
        };
        let Some((a, _, p)) = na_slucke(novy_zberac(&ds, true)) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let adresa = SocketAddr::from((a, p));
        // PC: _domov s menom a syntetickou ikonou S3, výber ikon a pokyny
        let s3 = dp.join("_domov").join("S3");
        std::fs::create_dir_all(dp.join("_domov").join("_ikony-na-vyber")).unwrap();
        std::fs::create_dir_all(&s3).unwrap();
        std::fs::write(dp.join("_domov").join("CITAJ-MA.txt"), "pokyny").unwrap();
        std::fs::write(dp.join("_domov").join("_ikony-na-vyber").join("a.png"), b"\x89PNG").unwrap();
        std::fs::write(s3.join("APLIKACIA.TXT"), "\u{feff}# poznámka\r\nmeno=Kino\r\n").unwrap();
        let mut ikona = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        ikona.extend_from_slice(b"IHDR");
        ikona.extend_from_slice(&[0, 0, 0, 96, 0, 0, 0, 96, 8, 6, 0, 0, 0, 0, 0, 0, 0]);
        std::fs::write(s3.join("IKONA.PNG"), &ikona).unwrap();
        let na_pc = |d: &std::path::Path| {
            let mut v: Vec<_> = walk(d);
            v.sort();
            v
        };
        let mut sv = synchronizacia::SietovyServer { adresa, kluc, nonce: synchronizacia::Nonce::default() };
        synchronizacia::synchronizuj(&mut sv, &dp).unwrap();
        assert!(!ds.join("_domov").exists(), "synchronizácia _domov neprenáša");
        // stav PC po prvej synchronizácii (zoznam zariadení vzniká synchronizáciou – nie H162)
        let pred = na_pc(&dp);
        let dpc = domov::Domov::default();
        let odovzdany = dpc.posli_serveru(&mut sv, &dp).unwrap().expect("odovzdaný serveru");
        // ďalšia synchronizácia: na PC nič nepribudlo ani nezmizlo (slot servera sa nevracia)
        synchronizacia::synchronizuj(&mut sv, &dp).unwrap();
        assert_eq!(na_pc(&dp), pred);
        // krabička bez balíka dostane celý (overený kľúčom domácnosti)
        let cislo = std::cell::Cell::new(0u32);
        let krabicka = |odtlacok: &str, kluc: [u8; 32], adresa: SocketAddr| {
            let s = Sprava::nova()
                .s("zariadenie", "Amlogic X96")
                .s("meno", "x96")
                .s("mac", "02:00:00:00:00:02")
                .s("ziadost", kd::ZIADOST)
                .s(kd::POLE_ODTLACKU, odtlacok);
            // H327: každá správa má nové číslo (nonce) – opakované zberač odmietne
            zber::poziadaj(adresa, &kluc, &dalsie_cislo(&cislo), &s, Duration::from_secs(3))
        };
        let d = krabicka("", kluc, adresa).unwrap();
        let kd::Odpoved::Novy(b, zapis) = kd::rozober_odpoved(&d).unwrap() else { panic!("bez balíka") };
        assert_eq!(b.s3.meno().as_deref(), Some("Kino"));
        assert_eq!(kd::odtlacok(&zapis), odovzdany.odtlacok);
        assert!(
            krabicka(&odovzdany.odtlacok, kluc, adresa).unwrap().is_empty(),
            "rovnaký odtlačok – bez zmeny"
        );
        assert!(krabicka("", [1; 32], adresa).is_err(), "cudzí kľúč");
        // reštart servera bez PC: nový zberač na tom istom priečinku dáva posledný balík
        let Some((a2, _, p2)) = na_slucke(novy_zberac(&ds, true)) else { return };
        let d = krabicka("", kluc, SocketAddr::from((a2, p2))).unwrap();
        assert_eq!(kd::odtlacok(&d), odovzdany.odtlacok);
        // server nebeží, krabičke odpovedá PC priamo z _domov
        let pc = novy_zberac(&dp, false);
        pc.server_nazive.store(false, std::sync::atomic::Ordering::Relaxed);
        let Some((a3, _, p3)) = na_slucke(pc) else { return };
        let d = krabicka("", kluc, SocketAddr::from((a3, p3))).unwrap();
        assert_eq!(kd::odtlacok(&d), odovzdany.odtlacok);
    }

    /// **H206:** pravidlá tematických zoznamov cez sieť – PC → server (`tematicke-odtlacok`, `tematicke-nastav`),
    /// krabička (`ziadost=tematicke`) dostane celé pravidlá len pri inom odtlačku; balík `_domov` sa nemení; stará
    /// krabička (žiadosť `domov`) dostane ten istý balík ako bez súboru pravidiel.
    #[test]
    fn h206_tematicke_pc_server_krabicka_cez_slucku() {
        use sklenik_korene::domov as kd;
        use sklenik_korene::tematicke as kt;
        let (ds, dp) = (docasny("h206-server"), docasny("h206-pc"));
        let kluc = [5u8; 32];
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&ds).unwrap(),
            ponuky: aktualizacia::Ponuky::novy(&ds),
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 12, 11, 9, 0, 0),
            hlas: Box::new(|_| {}),
            server: true,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, _, p)) = na_slucke(z) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let adresa = SocketAddr::from((a, p));
        let s3 = dp.join("_domov").join("S3");
        std::fs::create_dir_all(&s3).unwrap();
        std::fs::write(s3.join("APLIKACIA.TXT"), "meno=Kino\r\n").unwrap();
        let mut sv = synchronizacia::SietovyServer { adresa, kluc, nonce: synchronizacia::Nonce::default() };
        let balik = domov::Domov::default().posli_serveru(&mut sv, &dp).unwrap().expect("balík _domov");
        std::fs::write(dp.join("_domov").join(kt::SUBOR), "ZIMA | Zima | 1.12.–jar-1\r\n").unwrap();
        let t = tematicke::Tematicke::default();
        let odovzdane = t.posli_serveru(&mut sv, &dp).unwrap().expect("pravidlá odovzdané");
        assert!(t.posli_serveru(&mut sv, &dp).unwrap().is_none(), "bez zmeny nič");
        // balík _domov sa súborom pravidiel nezmenil – server ho od PC nedostane znova
        assert!(domov::Domov::default().posli_serveru(&mut sv, &dp).unwrap().is_none());
        let cislo = std::cell::Cell::new(0u32);
        let krabicka = |s: Sprava| {
            let s = s.s("zariadenie", "Amlogic X96").s("meno", "x96").s("mac", "02:00:00:00:00:02");
            // H327: každá správa má nové číslo (nonce) – opakované zberač odmietne
            zber::poziadaj(adresa, &kluc, &dalsie_cislo(&cislo), &s, Duration::from_secs(3)).unwrap()
        };
        let d = krabicka(Sprava::nova().s("ziadost", kt::ZIADOST).s(kt::POLE_ODTLACKU, ""));
        let kt::Odpoved::Nove(pr, zapis) = kt::rozober_odpoved(&d).unwrap() else { panic!("bez pravidiel") };
        assert_eq!(pr.text.as_deref(), Some("ZIMA | Zima | 1.12.–jar-1\r\n"));
        assert_eq!(kd::odtlacok(&zapis), odovzdane.odtlacok);
        let d = krabicka(Sprava::nova().s("ziadost", kt::ZIADOST).s(kt::POLE_ODTLACKU, &odovzdane.odtlacok));
        assert!(d.is_empty(), "rovnaký odtlačok – bez zmeny");
        // stará krabička: balík _domov s odtlačkom ako bez súboru pravidiel → bez zmeny
        let d = krabicka(Sprava::nova().s("ziadost", kd::ZIADOST).s(kd::POLE_ODTLACKU, &balik.odtlacok));
        assert!(d.is_empty(), "stará krabička nič nové nedostane");
    }

    /// **H337:** miesto domácnosti PC → server → TV krabička na slučke (kľúč domácnosti): server bez `_poloha.txt`
    /// dáva „nič“; súbor vlastníka na PC prenesie synchronizácia, krabička dostane miesto, pri rovnakom odtlačku
    /// prázdnu odpoveď a po pripísaní riadku na PC (a synchronizácii) nové miesto.
    #[test]
    fn h337_poloha_pc_server_krabicka_cez_slucku() {
        use sklenik_korene::domov as kd;
        use sklenik_korene::poloha as kp;
        let (ds, dp) = (docasny("h337-server"), docasny("h337-pc"));
        let kluc = [6u8; 32];
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&ds).unwrap(),
            ponuky: aktualizacia::Ponuky::novy(&ds),
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 12, 20, 10, 0, 0),
            hlas: Box::new(|_| {}),
            server: true,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, _, p)) = na_slucke(z) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let adresa = SocketAddr::from((a, p));
        let cislo = std::cell::Cell::new(0u32);
        let krabicka = |ma: &str| {
            let s = Sprava::nova()
                .s("ziadost", kp::ZIADOST)
                .s(kp::POLE_ODTLACKU, ma)
                .s("zariadenie", "Amlogic X96")
                .s("meno", "x96")
                .s("mac", "02:00:00:00:00:03");
            // H327: každá správa má nové číslo (nonce) – opakované zberač odmietne
            zber::poziadaj(adresa, &kluc, &dalsie_cislo(&cislo), &s, Duration::from_secs(3)).unwrap()
        };
        // server bez `_poloha.txt`: „nič“ (krabička vie, že miesto domácnosti nie je)
        let kp::Odpoved::Nove(nic, zapis_nic) = kp::rozober_odpoved(&krabicka("")).unwrap() else {
            panic!("bez odpovede")
        };
        assert_eq!(nic.poloha, None);
        assert!(krabicka(&kd::odtlacok(&zapis_nic)).is_empty(), "„nič“ s rovnakým odtlačkom – bez zmeny");
        // vlastník zapíše miesto na PC, synchronizácia ho prenesie na server
        std::fs::create_dir_all(&dp).unwrap();
        std::fs::write(dp.join(kp::SUBOR), "# miesto domácnosti\nobec=Trnava sirka=48.37 dlzka=17.58\n")
            .unwrap();
        let mut sv = synchronizacia::SietovyServer { adresa, kluc, nonce: synchronizacia::Nonce::default() };
        synchronizacia::synchronizuj(&mut sv, &dp).unwrap();
        assert!(ds.join(kp::SUBOR).exists(), "_poloha.txt na serveri");
        let kp::Odpoved::Nove(m, zapis) = kp::rozober_odpoved(&krabicka(&kd::odtlacok(&zapis_nic))).unwrap()
        else {
            panic!("bez miesta")
        };
        let p = m.poloha.unwrap();
        assert_eq!((p.obec.as_str(), p.sirka, p.dlzka), ("Trnava", 48.4, 17.6));
        assert!(krabicka(&kd::odtlacok(&zapis)).is_empty(), "rovnaký odtlačok – bez zmeny");
        // vlastník pripíše nový riadok – synchronizácia prenesie koniec súboru, krabička dostane nové miesto
        let mut f = std::fs::OpenOptions::new().append(true).open(dp.join(kp::SUBOR)).unwrap();
        f.write_all(b"obec=Nitra sirka=48.31 dlzka=18.09\n").unwrap();
        drop(f);
        synchronizacia::synchronizuj(&mut sv, &dp).unwrap();
        let kp::Odpoved::Nove(m2, _) = kp::rozober_odpoved(&krabicka(&kd::odtlacok(&zapis))).unwrap() else {
            panic!("bez zmeny")
        };
        assert_eq!(m2.poloha.unwrap().obec, "Nitra");
    }

    /// Všetky súbory pod `d` (relatívne cesty).
    fn walk(d: &std::path::Path) -> Vec<String> {
        fn prejdi(d: &std::path::Path, k: &std::path::Path, v: &mut Vec<String>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    prejdi(&p, k, v);
                } else {
                    v.push(p.strip_prefix(k).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut v = Vec::new();
        prejdi(d, d, &mut v);
        v
    }

    /// A11: záložný zberač na PC nájde server (vlastné hľadanie), krabičke odpovedá len server, synchronizácia cez sieť
    /// overená kľúčom domácnosti; s cudzím kľúčom server nič nevydá.
    #[test]
    fn server_a_zalozny_zberac_cez_slucku() {
        let (ds, dp) = (docasny("server"), docasny("pc"));
        let kluc = [9u8; 32];
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&ds).unwrap(),
            ponuky: aktualizacia::Ponuky::novy(&ds),
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 11, 28, 13, 0, 0),
            hlas: Box::new(|_| {}),
            server: true,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, h, p)) = na_slucke(z) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let adresa =
            synchronizacia::najdi_server(&[SocketAddr::from((a, h))], Duration::from_secs(3)).unwrap();
        assert_eq!(adresa.port(), p);
        // krabička pošle záznam serveru
        let s = Sprava::nova()
            .s("zariadenie", "Hardkernel ODROID-C4")
            .s("meno", "odroid-tv")
            .s("mac", "02:00:00:00:00:01")
            .s("verzia", "a11")
            .s("beh", "beh-1")
            .s("zaznam", "0")
            .s_obsahom(b"meranie 0\n".to_vec());
        let ok = zber::posli(adresa, &kluc, &[1; 12], &s, Duration::from_secs(3)).unwrap();
        assert!(ok.starts_with("ok"), "{ok}");
        std::fs::create_dir_all(dp.join("_aktualizacia").join("klic-aarch64")).unwrap();
        std::fs::write(dp.join("_aktualizacia").join("klic-aarch64").join("popis.txt"), "popis").unwrap();
        let mut sv = synchronizacia::SietovyServer { adresa, kluc, nonce: synchronizacia::Nonce::default() };
        let v = synchronizacia::synchronizuj(&mut sv, &dp).unwrap();
        // balíky aktualizácie sa neprenášajú (antivírus na PC, 28. 11. 2026)
        assert!(v.stiahnute_b > 0 && v.nahrate_b == 0, "{v:?}");
        let zaznamy: Vec<_> =
            synchronizacia::zoznam(&dp).into_keys().filter(|c| c.ends_with("zaznamy.txt")).collect();
        assert_eq!(zaznamy.len(), 1, "{zaznamy:?}");
        assert_eq!(std::fs::read_to_string(dp.join(&zaznamy[0])).unwrap(), "meranie 0\n");
        assert!(!ds.join("_aktualizacia").exists(), "balíky aktualizácie sa neprenášajú");
        // cudzí kľúč – server neodpovie overene
        let mut cudzi =
            synchronizacia::SietovyServer { adresa, kluc: [1; 32], nonce: synchronizacia::Nonce::default() };
        assert!(synchronizacia::synchronizuj(&mut cudzi, &dp).is_err());
    }

    /// H327 (mapa H326, bod 6): ten istý rámec poslaný druhý raz zberač odmietne **bez odpovede** – druhá odpoveď by
    /// bola zašifrovaná tým istým kľúčom a číslom ako prvá. Záznam sa uloží len raz.
    #[test]
    fn h327_opakovany_ramec_bez_odpovede() {
        let d = docasny("h327-nonce");
        let kluc = [7u8; 32];
        let hlasenia = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let h2 = hlasenia.clone();
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&d).unwrap(),
            ponuky: aktualizacia::Ponuky::novy(&d),
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 12, 18, 16, 0, 0),
            hlas: Box::new(move |t| h2.lock().unwrap().push(t.to_string())),
            server: true,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, _, p)) = na_slucke(z.clone()) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let adresa = SocketAddr::from((a, p));
        let s = Sprava::nova()
            .s("zariadenie", "X96 Max Plus")
            .s("mac", "02:00:00:00:00:27")
            .s("verzia", "h327")
            .s("beh", "beh-h327")
            .s("zaznam", "0")
            .s_obsahom(b"meranie\n".to_vec());
        let nonce = [0x27u8; 12];
        let ramec = zber::zabal(&kluc, &nonce, &s.do_bajtov());
        let posli_ramec = |ramec: &[u8]| -> std::io::Result<Vec<u8>> {
            use std::io::Write;
            let mut t = std::net::TcpStream::connect_timeout(&adresa, Duration::from_secs(3))?;
            t.set_read_timeout(Some(Duration::from_secs(3)))?;
            t.write_all(ramec)?;
            zber::citaj_ramec(&mut t)
        };
        // prvý raz: overená odpoveď
        let prva = posli_ramec(&ramec).unwrap();
        assert!(zber::over_odpoved(&kluc, &nonce, &prva).unwrap().starts_with("ok"));
        // ten istý rámec znova (zachytený v sieti): spojenie sa zavrie bez odpovede
        assert!(posli_ramec(&ramec).is_err(), "na opakovaný rámec zberač nesmie odpovedať");
        assert!(posli_ramec(&ramec).is_err());
        assert_eq!(z.nonce.odmietnute(), 2);
        // nová správa s novým číslom prejde ďalej
        let ok = zber::posli(adresa, &kluc, &[0x28; 12], &s, Duration::from_secs(3)).unwrap();
        assert!(ok.starts_with("ok"), "{ok}");
        // záznam je uložený raz a okno dostalo jedno hlásenie o opakovaní
        let zaznamy: Vec<_> =
            synchronizacia::zoznam(&d).into_keys().filter(|c| c.ends_with("zaznamy.txt")).collect();
        assert_eq!(zaznamy.len(), 1, "{zaznamy:?}");
        assert_eq!(std::fs::read_to_string(d.join(&zaznamy[0])).unwrap(), "meranie\n");
        let h = hlasenia.lock().unwrap();
        assert_eq!(h.iter().filter(|t| t.contains("opakovaný rámec")).count(), 1, "{h:?}");
        drop(h);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stredoeuropsky_cas() {
        // 28. 11. 2026 21:22:22 UTC → 22:22:22 SEČ; 29. 3. 2026 (posledná nedeľa marca) 1:00 UTC → SELČ
        assert_eq!(z_unix(1_795_900_942 + stredoeuropsky_posun_s(1_795_900_942)), (2026, 11, 28, 22, 22, 22));
        assert_eq!(dni_od_1970(2026, 3, 29), 20_541);
        let zmena = 20_541 * 86_400 + 3600;
        assert_eq!(stredoeuropsky_posun_s(zmena - 1), 3600);
        assert_eq!(stredoeuropsky_posun_s(zmena), 7200);
        // 25. 10. 2026 (posledná nedeľa októbra) 1:00 UTC → späť SEČ
        let spat = dni_od_1970(2026, 10, 25) as u64 * 86_400 + 3600;
        assert_eq!((stredoeuropsky_posun_s(spat - 1), stredoeuropsky_posun_s(spat)), (7200, 3600));
        assert_eq!(stredoeuropsky_posun_s(2), 0, "hodiny pred nastavením zo siete");
        assert_eq!(z_unix(0), (1970, 1, 1, 0, 0, 0));
    }

    #[test]
    fn utc_datum() {
        let c = utc();
        assert!(c.0 >= 2026 && (1..=12).contains(&c.1) && (1..=31).contains(&c.2));
    }

    /// Krabička nájde zberač, pošle dva záznamy a koniec; zberač ich uloží a odpovie overenou odpoveďou.
    /// Cudzí kľúč zberač odmietne.
    #[test]
    fn hladanie_prenos_a_ulozenie_cez_slucku() {
        let d = docasny("zberac-skuska");
        let kluc = [5u8; 32];
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&d).unwrap(),
            ponuky: aktualizacia::Ponuky::novy(&d),
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 11, 27, 17, 6, 0),
            hlas: Box::new(|_| {}),
            server: false,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, h, p)) = na_slucke(z) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let ciel = SocketAddr::from((a, h));
        let adresa = zber::najdi(ciel, "odroid-tv", Duration::from_secs(3)).unwrap();
        assert_eq!(adresa.port(), p);
        let sprava = |zaznam: &str, obsah: &str| {
            Sprava::nova()
                .s("zariadenie", "Hardkernel ODROID-C4")
                .s("meno", "odroid-tv")
                .s("verzia", "abc1234")
                .s("beh", "beh-1")
                .s("subor", "01-Hardkernel-ODROID-C4-SD.txt")
                .s("zaznam", zaznam)
                .s_obsahom(obsah.as_bytes().to_vec())
        };
        let t = Duration::from_secs(5);
        assert_eq!(zber::posli(adresa, &kluc, &[1; 12], &sprava("0", "z0\n"), t).unwrap(), "ok");
        assert_eq!(zber::posli(adresa, &kluc, &[2; 12], &sprava("3", "z3\n"), t).unwrap(), "ok");
        assert_eq!(
            zber::posli(adresa, &kluc, &[3; 12], &sprava("hotove", "").s("stav", "hotove"), t).unwrap(),
            "ok"
        );
        assert!(zber::posli(adresa, &[6; 32], &[4; 12], &sprava("x", "cudzí\n"), t).is_err(), "cudzí kľúč");
        // bez MAC adresy: priečinok podľa modelu a mena; meno zo Zapisovača je aj poznámka k meraniu (R254)
        let m = d.join("hardkernel-odroid-c4 (odroid-tv)").join("2026-11-27 17-06 abc1234 – odroid-tv");
        assert_eq!(std::fs::read_to_string(m.join("01-Hardkernel-ODROID-C4-SD.txt")).unwrap(), "z0\nz3\n");
        assert!(m.join("HOTOVE.txt").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A11 (4. 12. 2026): záložný zberač na PC pri živom serveri krabičke neodpovie ani na hľadanie, ani na
    /// správu (spojenie zavrie bez odpovede – krabička zabudne adresu PC a nájde server); nič neuloží. Keď server
    /// nebeží, odpovedá znova normálne.
    #[test]
    fn a11_pc_pri_zivom_serveri_posle_krabicku_na_server() {
        let d = docasny("zberac-presmerovanie");
        let kluc = [7u8; 32];
        let hlasene = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&d).unwrap(),
            ponuky: aktualizacia::Ponuky::novy(&d),
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 12, 4, 0, 14, 0),
            hlas: Box::new({
                let h = hlasene.clone();
                move |t| h.lock().unwrap().push(t.to_string())
            }),
            server: false,
            server_nazive: std::sync::atomic::AtomicBool::new(false),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, h, p)) = na_slucke(z.clone()) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let ciel = SocketAddr::from((a, h));
        let t = Duration::from_secs(3);
        let sprava = |zaznam: &str| {
            Sprava::nova()
                .s("zariadenie", "Raspberry Pi 5 Model B Rev 1.0")
                .s("meno", "rpi5")
                .s("mac", "02:00:00:00:00:06")
                .s("verzia", "67b75f9")
                .s("beh", "beh-1")
                .s("subor", "108-RPi-5-B-Rev-1.0-SD.txt")
                .s("zaznam", zaznam)
                .s_obsahom(b"z\n".to_vec())
        };
        // server nebeží: PC odpovedá (krabička si zapamätá jeho adresu)
        let adresa = zber::najdi(ciel, "rpi5", t).unwrap();
        assert_eq!(adresa.port(), p);
        assert_eq!(zber::posli(adresa, &kluc, &[1; 12], &sprava("0"), t).unwrap(), "ok");
        // server beží: na hľadanie PC mlčí a spojenie s uloženou adresou zavrie bez odpovede
        z.server_nazive.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(
            zber::najdi(ciel, "rpi5", Duration::from_millis(500)).is_err(),
            "PC nesmie odpovedať na hľadanie"
        );
        for n in 2..4u8 {
            let e = zber::posli(adresa, &kluc, &[n; 12], &sprava("1"), t).unwrap_err();
            assert!(e.starts_with("odpoveď") || e.starts_with("odoslanie"), "{e}");
        }
        let riadky = hlasene.lock().unwrap().clone();
        let presmerovane: Vec<_> = riadky.iter().filter(|r| r.contains("krabička nájde server")).collect();
        assert_eq!(presmerovane.len(), 1, "riadok len raz na krabičku: {riadky:?}");
        // nič z presmerovaných správ sa neuložilo (zostali v rade krabičky pre server)
        let ulozene = synchronizacia::zoznam(&d);
        let zaznamy: Vec<_> = ulozene.keys().filter(|c| c.contains("108-RPi-5")).collect();
        assert_eq!(zaznamy.len(), 1, "{zaznamy:?}");
        assert_eq!(std::fs::read_to_string(d.join(zaznamy[0])).unwrap(), "z\n");
        // server nebeží: PC odpovedá znova
        z.server_nazive.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(zber::najdi(ciel, "rpi5", t).is_ok());
        assert_eq!(zber::posli(adresa, &kluc, &[9; 12], &sprava("1"), t).unwrap(), "ok");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H328:** postupné nasadenie cez skutočné spojenie – balík s `nasadenie.txt` dostane najprv krabička 01;
    /// krabička 02 nedostane ponuku, kým 01 verziu neoverí; keď sa 01 vráti na starú verziu, nasadenie sa zastaví
    /// pre všetkých; miestny súbor servera `NASADENIE.TXT` (`uvolnit=`) verziu pustí.
    #[test]
    fn h328_postupne_nasadenie_cez_slucku() {
        use sklenik_korene::aktualizacia as balik;
        let d = docasny("zberac-nasadenie");
        let kluc = [9u8; 32];
        let riadky = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let r2 = riadky.clone();
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&d).unwrap(),
            ponuky: aktualizacia::Ponuky::novy(&d),
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 12, 18, 16, 0, 0),
            hlas: Box::new(move |t| r2.lock().unwrap().push(t.to_string())),
            server: false,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let krabicka = |mac: &str, verzia: &str| {
            Sprava::nova()
                .s("zariadenie", "Raspberry Pi 5 Model B Rev 1.0")
                .s("mac", mac)
                .s("verzia", verzia)
                .s("beh", "beh-h328")
                .s("aktualizacia", "1")
                .s("arch", "aarch64")
                .s("cas", "1000")
        };
        let (k1, k2) = ("2c:cf:67:00:00:01", "2c:cf:67:00:00:02");
        // čísla krabičiek prideľuje zoznam zariadení – skúšobná je tá prvá
        let c1 = nasadenie::cislo(&z.sklad.kto(&krabicka(k1, "abc1234"))).to_string();
        let c2 = nasadenie::cislo(&z.sklad.kto(&krabicka(k2, "abc1234"))).to_string();
        assert!(!c1.is_empty() && !c2.is_empty() && c1 != c2, "{c1} {c2}");
        let b = z.ponuky.priecinok("klic", "aarch64").unwrap();
        let nastavenie = nasadenie::SUBOR_V_BALIKU.split('/').fold(b.clone(), |p, k| p.join(k));
        std::fs::create_dir_all(nastavenie.parent().unwrap()).unwrap();
        std::fs::write(&nastavenie, format!("postupne=ano\nporadie={c1}\ncakanie_min=10\n")).unwrap();
        std::fs::write(b.join("init"), b"KLIC").unwrap();
        balik::zbal_priecinok(&b, "klic", "aarch64", "f00d123", 2_000).unwrap();
        let Some((a, _, p)) = na_slucke(z.clone()) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let adresa = SocketAddr::from((a, p));
        let t = Duration::from_secs(5);
        // každý rámec má nové nonce
        let n = std::cell::Cell::new(0u8);
        let nonce = || {
            n.set(n.get() + 1);
            [n.get(); 12]
        };
        let posli = |s: Sprava| zber::posli(adresa, &kluc, &nonce(), &s, t).unwrap();
        let otazka = |mac: &str, verzia: &str| krabicka(mac, verzia).s("ziadost", "ponuka");
        // prvá krabička je skúšobná a dostane ponuku; druhá čaká
        assert_eq!(posli(otazka(k1, "abc1234")), "ok nova=f00d123", "{:?}", riadky.lock().unwrap());
        assert_eq!(posli(otazka(k2, "abc1234")), "ok", "druhá čaká na skúšobnú krabičku");
        assert_eq!(z.ponuky.nasadenie.stav().unwrap().skusobna, Some(c1.clone()));
        // 01 sťahuje, beží na novej verzii, potvrdí ju a domeria – 02 stále čaká (10 min bez chyby)
        let kus = krabicka(k1, "abc1234")
            .s("ziadost", "kus")
            .s("druh", "klic")
            .s("nova", "f00d123")
            .s("subor", "init")
            .s("od", "0")
            .s("kolko", "4");
        assert_eq!(zber::poziadaj(adresa, &kluc, &nonce(), &kus, t).unwrap(), b"KLIC");
        let potvrdena = krabicka(k1, "f00d123")
            .s("ziadost", "hlasenie")
            .s("text", "aktualizácia f00d123 potvrdená (beží)");
        assert_eq!(posli(potvrdena), "ok");
        let hotove = krabicka(k1, "f00d123")
            .s("subor", "01-RPi5.txt")
            .s("zaznam", "1")
            .s("stav", "hotove")
            .s_obsahom(b"z\n".to_vec());
        assert_eq!(posli(hotove), "ok");
        let s = z.ponuky.nasadenie.stav().unwrap();
        assert!(
            s.stiahla_od.is_some() && s.bezi_od.is_some() && s.potvrdena && s.hotove && !s.uvolnena,
            "{s:?}"
        );
        assert_eq!(posli(otazka(k2, "abc1234")), "ok", "čas bez chyby ešte neprešiel");
        // 01 sa vrátila na starú verziu → zastavené pre všetkých, aj pre ňu samu
        assert_eq!(posli(otazka(k1, "abc1234")), "ok");
        assert_eq!(posli(otazka(k2, "abc1234")), "ok");
        assert!(z.ponuky.nasadenie.stav().unwrap().zastavena.is_some());
        // rozhodnutie človeka na serveri: uvolnit=<verzia>
        std::fs::write(d.join(aktualizacia::PRIECINOK).join(nasadenie::SUBOR_MIESTNY), "uvolnit=f00d123\n")
            .unwrap();
        assert_eq!(posli(otazka(k2, "abc1234")), "ok nova=f00d123");
        let riadky = riadky.lock().unwrap().join("\n");
        for cast in [
            format!("skúšobná krabička je {c1}"),
            "zatiaľ neponúkam".to_string(),
            format!("samomeranie skúšobnej krabičky {c1} dobehlo"),
            "ZASTAVENÉ".to_string(),
            "uvoľnené pre všetky krabičky".to_string(),
        ] {
            assert!(riadky.contains(&cast), "chýba „{cast}“ v:\n{riadky}");
        }
        assert!(std::fs::read_to_string(d.join("_prehlad.txt")).unwrap().contains("ZASTAVENÉ"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// R264: zberač ponúkne novšiu verziu v odpovedi „ok“, krabička stiahne popis a súbory po kusoch (kód
    /// krabičky z KORENÍ) a dostane presne tie isté bajty; tá istá verzia sa už neponúkne; stará krabička
    /// (bez `aktualizacia=1`) dostane len „ok“.
    #[test]
    fn r264_aktualizacia_cez_slucku() {
        use sklenik_korene::aktualizacia as balik;
        let d = docasny("zberac-aktualizacia");
        let kluc = [9u8; 32];
        let ponuky = aktualizacia::Ponuky::skusobne(&d);
        let b = ponuky.priecinok("klic", "aarch64").unwrap();
        std::fs::create_dir_all(b.join("usr").join("bin")).unwrap();
        let klic: Vec<u8> = (0..(balik::KUS_B * 2 + 777)).map(|i| (i * 7 % 251) as u8).collect();
        std::fs::write(b.join("init"), &klic).unwrap();
        std::fs::write(b.join("usr").join("bin").join("hevc_meranie"), b"HEVC").unwrap();
        balik::zbal_priecinok(&b, "klic", "aarch64", "f00d123", 2_000).unwrap();
        let podpis = b.join(sklenik_korene::podpis_balika::SUBOR);
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&d).unwrap(),
            ponuky,
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 11, 27, 23, 30, 0),
            hlas: Box::new(|_| {}),
            server: false,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, _, p)) = na_slucke(z) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let adresa = SocketAddr::from((a, p));
        let t = Duration::from_secs(5);
        let identita_s_casom = |verzia: &str, cas: &str| {
            Sprava::nova()
                .s("zariadenie", "Raspberry Pi 5 Model B Rev 1.0")
                .s("mac", "2c:cf:67:00:00:06")
                .s("verzia", verzia)
                .s("beh", "beh-r264")
                .s("aktualizacia", "1")
                .s("arch", "aarch64")
                .s("cas", cas)
        };
        let identita = |verzia: &str| identita_s_casom(verzia, "1000");
        let zaznam =
            identita("abc1234").s("subor", "01-RPi5.txt").s("zaznam", "1").s_obsahom(b"z\n".to_vec());
        assert_eq!(zber::posli(adresa, &kluc, &[1; 12], &zaznam, t).unwrap(), "ok nova=f00d123");
        let stara = Sprava::nova().s("zariadenie", "RPi 5").s("verzia", "abc1234").s("zaznam", "2");
        assert_eq!(zber::posli(adresa, &kluc, &[2; 12], &stara, t).unwrap(), "ok", "stará karta len „ok“");
        let otazka = identita("abc1234").s("ziadost", "ponuka");
        assert_eq!(zber::posli(adresa, &kluc, &[3; 12], &otazka, t).unwrap(), "ok nova=f00d123");
        // sťahovanie: každá žiadosť má nové nonce
        let mut n = 10u8;
        let mut ziadaj = |s: Sprava| {
            n += 1;
            zber::poziadaj(adresa, &kluc, &[n; 12], &s, t)
        };
        let mut stiahni = |nova: &str, kroky: &mut u32| {
            let mut z = balik::Ziadost {
                ziadaj: &mut ziadaj,
                zaklad: &identita("abc1234"),
                druh: "klic",
                arch: "aarch64",
                nova,
                kluce: &orchidea_kryptografia::dvojpodpis::SKUSOBNE_KLUCE,
                povinny: true,
            };
            balik::stiahni(&mut z, &mut |_| Ok(()), &mut |_, _| *kroky += 1)
        };
        // H505: krabička, ktorá vyžaduje podpis, nepodpísanú ani zle podpísanú verziu nedostane a sama ju neprijme;
        // staršia krabička (bez `podpis=1`) ju dostala (vyššie)
        let nova_otazka =
            |n: u8| zber::posli(adresa, &kluc, &[n; 12], &otazka.clone().s("podpis", "1"), t).unwrap();
        let mut kroky = 0;
        assert_eq!(nova_otazka(50), "ok", "balík ešte nemá podpis");
        assert_eq!(stiahni("f00d123", &mut kroky).unwrap_err(), balik::Chyba::BezPodpisu);
        std::fs::write(&podpis, b"alg=nic\n").unwrap();
        assert_eq!(nova_otazka(51), "ok", "zlý podpis");
        assert!(matches!(stiahni("f00d123", &mut kroky), Err(balik::Chyba::Odmietnuty(_))));
        assert_eq!(kroky, 0, "žiadny súbor sa nesťahoval");
        crate::podpis::skusobny(&b);
        assert_eq!(nova_otazka(52), "ok nova=f00d123", "vlastník podpísal");
        let (st, bez_podpisu) = stiahni("f00d123", &mut kroky).unwrap();
        assert_eq!(bez_podpisu, None);
        assert_eq!(st.balik.verzia, "f00d123");
        assert_eq!(st.subory, vec![klic.clone(), b"HEVC".to_vec()]);
        assert_eq!(kroky, 4, "KLÍČ v 3 kusoch, HEVC v 1");
        // iná verzia, než je ponúkaná, sa nepošle
        assert!(stiahni("0000000", &mut kroky).is_err());
        // krabička s ponúkanou verziou (alebo novšou) už ponuku nedostane
        let nova = identita("f00d123").s("ziadost", "ponuka");
        assert_eq!(zber::posli(adresa, &kluc, &[40; 12], &nova, t).unwrap(), "ok");
        let novsia = identita_s_casom("1234abc", "3000").s("ziadost", "ponuka");
        assert_eq!(zber::posli(adresa, &kluc, &[41; 12], &novsia, t).unwrap(), "ok");
        // hlásenie krabičky ide do prehľadu
        let h = identita("f00d123").s("ziadost", "hlasenie").s("text", "aktualizácia f00d123 potvrdená");
        assert_eq!(zber::posli(adresa, &kluc, &[42; 12], &h, t).unwrap(), "ok");
        assert!(
            std::fs::read_to_string(d.join("_prehlad.txt"))
                .unwrap()
                .contains("aktualizácia f00d123 potvrdená")
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A18: zberač s balíkom krabičiek (len zoznam médií) a médiami v sklade. Krabička (kód KORENÍ – ten istý volá
    /// KLÍČ) stiahne balík, potom chýbajúce médiá po kusoch na „kartu“, overí ich a hľadanie médií ich nájde.
    /// Pokazený kus → súbor sa zahodí a stiahne sa pri ďalšej synchronizácii; neznáme médium ani neznáma (budúca)
    /// žiadosť zberač nepokazia a krabička starší zberač rozpozná.
    #[test]
    fn a18_media_cez_slucku() {
        use sklenik_korene::{aktualizacia as balik, media};
        let d = docasny("zberac-media");
        let karta = docasny("krabicka-karta");
        let pamat = docasny("krabicka-pamat");
        let kluc = [11u8; 32];
        let ponuky = aktualizacia::Ponuky::novy(&d);
        // médiá zostavené ako v CI (orchidea-zberac --media)
        let zdroj = d.join("zdroj-medii");
        std::fs::create_dir_all(zdroj.join("hevc")).unwrap();
        std::fs::create_dir_all(zdroj.join("zvuk")).unwrap();
        let hevc: Vec<u8> = (0..(balik::KUS_B * 2 + 99)).map(|i| (i * 3 % 241) as u8).collect();
        std::fs::write(zdroj.join("hevc").join("film1080.hevc"), &hevc).unwrap();
        std::fs::write(zdroj.join("zvuk").join("hudba.flac.zvuk"), b"fLaC skusobny zvuk").unwrap();
        std::fs::write(zdroj.join("zvuk").join("ODTLACKY.TXT"), b"hudba.flac.zvuk 00\n").unwrap();
        let zoznam = media::zostav(&zdroj).unwrap();
        // balík krabičiek: programy a zoznam médií, médiá nie
        let b = ponuky.priecinok("klic", "aarch64").unwrap();
        let zoznam_v_baliku = media::ZOZNAM.split('/').fold(b.clone(), |p, k| p.join(k));
        std::fs::create_dir_all(zoznam_v_baliku.parent().unwrap()).unwrap();
        std::fs::write(&zoznam_v_baliku, zoznam.do_textu()).unwrap();
        std::fs::write(b.join("init"), b"KLIC-A18").unwrap();
        balik::zbal_priecinok(&b, "klic", "aarch64", "a18a18a", 3_000).unwrap();
        // sklad médií servera (ako po stiahnutí z vydania)
        for s in &zoznam.subory {
            let data = std::fs::read(s.cesta.split('/').fold(zdroj.clone(), |p, k| p.join(k))).unwrap();
            media::uloz(&ponuky.sklad_medii(), s, &data, &|_| {}).unwrap();
        }
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&d).unwrap(),
            ponuky,
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 12, 4, 10, 0, 0),
            hlas: Box::new(|_| {}),
            server: true,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, _, p)) = na_slucke(z) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let adresa = SocketAddr::from((a, p));
        let t = Duration::from_secs(5);
        let identita = Sprava::nova()
            .s("zariadenie", "Raspberry Pi 3 Model B Plus Rev 1.4")
            .s("mac", "b8:27:eb:00:00:03")
            .s("verzia", "a18a18a")
            .s("beh", "beh-a18")
            .s("aktualizacia", "1")
            .s("arch", "aarch64")
            .s("cas", "3000");
        let mut n = 0u16;
        let mut ziadaj = |s: Sprava| {
            n += 1;
            let mut nonce = [0u8; 12];
            nonce[..2].copy_from_slice(&n.to_le_bytes());
            zber::poziadaj(adresa, &kluc, &nonce, &s, t)
        };
        // balík prejde ako doteraz (R264) a nesie len zoznam médií
        let mut balik_klic = balik::Ziadost {
            ziadaj: &mut ziadaj,
            zaklad: &identita,
            druh: "klic",
            arch: "aarch64",
            nova: "a18a18a",
            kluce: &orchidea_kryptografia::dvojpodpis::SKUSOBNE_KLUCE,
            povinny: false,
        };
        let (st, _) = balik::stiahni(&mut balik_klic, &mut |_| Ok(()), &mut |_, _| {}).unwrap();
        assert_eq!(st.balik.subory.len(), 2, "init a media.txt");
        let i = st.balik.subory.iter().position(|s| s.cesta == media::ZOZNAM).expect("zoznam médií v balíku");
        assert_eq!(media::Zoznam::z_textu(std::str::from_utf8(&st.subory[i]).unwrap()).unwrap(), zoznam);
        // krabička: pokazený prvý kus toku HEVC → tok sa zahodí, ostatné médiá sa uložia
        let sklad_karty = karta.join(media::PRIECINOK_KARTY);
        let mut k = |f: &mut dyn FnMut(&std::path::Path) -> Result<(), media::Chyba>| f(&sklad_karty);
        let o_hevc = balik::hex(&balik::odtlacok(&hevc));
        let v = media::synchronizuj(
            &mut |s: Sprava| {
                let pokazit = s.pole("odtlacok") == Some(o_hevc.as_str()) && s.pole("od") == Some("0");
                let mut r = ziadaj(s);
                if let (true, Ok(d)) = (pokazit, r.as_mut()) {
                    d[10] ^= 0x55;
                }
                r
            },
            &identita,
            &zoznam,
            &mut k,
            &|_| None,
            &|_| {},
            &mut || false,
        )
        .unwrap();
        assert_eq!((v.stiahnutych, v.chyby.len()), (2, 1), "{v:?}");
        let hladaj = |c: &str| media::najdi(c, &pamat, Some(&zoznam), Some(&sklad_karty));
        assert_eq!(hladaj("hevc/film1080.hevc"), media::Najdene::Nie, "pokazený tok sa neuložil");
        // ďalšia synchronizácia: len chýbajúci tok, potom ho hľadanie nájde a obsah sedí
        let v =
            media::synchronizuj(&mut ziadaj, &identita, &zoznam, &mut k, &|_| None, &|_| {}, &mut || false)
                .unwrap();
        assert_eq!((v.stiahnutych, v.uz_boli, v.bajtov), (1, 2, hevc.len() as u64), "{v:?}");
        for s in &zoznam.subory {
            let media::Najdene::VSklade(_, najdeny) = hladaj(&s.cesta) else {
                panic!("{} sa nenašiel", s.cesta)
            };
            assert_eq!(&najdeny, s);
            assert_eq!(media::citaj_overene(&sklad_karty, s).unwrap().len() as u64, s.velkost);
        }
        assert_eq!(
            media::citaj_overene(&sklad_karty, zoznam.subor("hevc/film1080.hevc").unwrap()).unwrap(),
            hevc
        );
        // médium, ktoré zberač nemá: chyba bajtmi, nie pád; krabička ho preskočí
        let nie = identita
            .clone()
            .s("ziadost", media::ZIADOST)
            .s("odtlacok", &"0".repeat(64))
            .s("od", "0")
            .s("kolko", "1");
        assert!(ziadaj(nie).unwrap_err().contains("na zberači nie je"));
        // budúca žiadosť, ktorú tento zberač nepozná: odpoveď textom – krabička ju rozpozná (tak odpovie aj zberač pred
        // A18 na žiadosť o médiá) a zberač odpovedá ďalej
        let buduca = identita.clone().s("ziadost", "media-buduca").s("od", "0").s("kolko", "1");
        assert!(ziadaj(buduca).unwrap_err().contains(zber::BEZ_ZNACKY));
        let otazka = identita.clone().s("ziadost", "ponuka");
        assert_eq!(zber::posli(adresa, &kluc, &[200; 12], &otazka, t).unwrap(), "ok");
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&karta);
        let _ = std::fs::remove_dir_all(&pamat);
    }

    /// R272: zberač na PC si zo servera prevezme novší balík zberača pre Windows (popis, súbory po kusoch, overenie
    /// BLAKE3, výmena priečinka); rovnakú verziu druhý raz nesťahuje; krabičke sa tým nič neponúka.
    #[test]
    fn r272_pc_prevezme_zberac_zo_servera() {
        use sklenik_korene::{aktualizacia as balik, podpis_balika};
        let (ds, dp) = (docasny("r272-server"), docasny("r272-pc"));
        std::fs::create_dir_all(&dp).unwrap();
        let kluc = [7u8; 32];
        let ponuky = aktualizacia::Ponuky::skusobne(&ds);
        let b = ponuky.priecinok("zberac", "windows-x86_64").unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let exe: Vec<u8> = (0..(balik::KUS_B + 4321)).map(|i| (i * 13 % 251) as u8).collect();
        std::fs::write(b.join("orchidea-zberac.exe"), &exe).unwrap();
        std::fs::write(b.join("sadic.exe"), b"SADIC").unwrap();
        balik::zbal_priecinok(&b, "zberac", "windows-x86_64", "beef123", 5_000).unwrap();
        let z = Arc::new(siet::Zberac {
            sklad: sklad::Sklad::novy(&ds).unwrap(),
            ponuky,
            kluc: Box::new(move || Some(kluc)),
            cas: || (2026, 11, 29, 14, 0, 0),
            hlas: Box::new(|_| {}),
            server: true,
            server_nazive: Default::default(),
            spojenia: Default::default(),
            sledovanie: None,
            domov: Default::default(),
            tematicke: Default::default(),
            internet: Default::default(),
            nonce: Default::default(),
        });
        let Some((a, _, p)) = na_slucke(z) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let mut sv = synchronizacia::SietovyServer {
            adresa: SocketAddr::from((a, p)),
            kluc,
            nonce: synchronizacia::Nonce::default(),
        };
        let mut stav = synchronizacia::Prevzatie::default();
        let mut prevezmi = |dp: &std::path::Path, arch: &str, verzia: &str, cas: u64| {
            let kluce = &orchidea_kryptografia::dvojpodpis::SKUSOBNE_KLUCE;
            let z = synchronizacia::Zberac { arch, verzia, cas, kluce };
            synchronizacia::prevezmi_zberac(&mut sv, dp, &z, &mut stav)
        };
        let w = "windows-x86_64";
        let akt = |d: &std::path::Path| d.join(aktualizacia::PRIECINOK);
        let ciel = akt(&dp).join("zberac-windows-x86_64");
        // H505: PC, ktoré platný podpis ešte nevidelo, prevezme aj nepodpísaný balík (ako zberač spred H505)
        assert_eq!(prevezmi(&dp, w, "abc0001", 1_000).unwrap().as_deref(), Some("beef123"));
        assert!(!podpis_balika::Stav::citaj(&akt(&dp)).povinny);
        assert_eq!(std::fs::read(ciel.join("orchidea-zberac.exe")).unwrap(), exe);
        // podpísaná novšia verzia podpis na PC zapne
        balik::zbal_priecinok(&b, "zberac", w, "beef456", 6_000).unwrap();
        crate::podpis::skusobny(&b);
        assert_eq!(prevezmi(&dp, w, "abc0001", 1_000).unwrap().as_deref(), Some("beef456"));
        assert!(podpis_balika::Stav::citaj(&akt(&dp)).povinny);
        assert_eq!(std::fs::read(ciel.join("sadic.exe")).unwrap(), b"SADIC");
        // balík na PC je platný aj s podpisom (Ponuky ho overia) a ponúka sa ako pripravený
        let pc = aktualizacia::Ponuky::skusobne(&dp);
        assert_eq!(pc.podpisany("zberac", w).unwrap().unwrap().0.verzia, "beef456");
        // druhý raz nič (už je), aktuálna verzia na PC nič, iná architektúra nič
        assert_eq!(prevezmi(&dp, w, "abc0001", 1_000).unwrap(), None);
        assert_eq!(prevezmi(&dp, w, "beef456", 6_000).unwrap(), None);
        assert_eq!(prevezmi(&dp, "linux-x86_64", "abc0001", 1_000).unwrap(), None);
        // ďalšia verzia bez podpisu: server ju takému PC neponúkne, zberač spred H505 ju dostane
        balik::zbal_priecinok(&b, "zberac", w, "beef789", 7_000).unwrap();
        let podpis = b.join(podpis_balika::SUBOR);
        std::fs::remove_file(&podpis).unwrap();
        assert_eq!(prevezmi(&dp, w, "beef456", 6_000).unwrap(), None);
        let otazka = Sprava::nova().s("ziadost", "ponuka-zberaca").s("arch", w).s("cas", "1000");
        let t = Duration::from_secs(5);
        let stary = zber::posli(SocketAddr::from((a, p)), &kluc, &[99; 12], &otazka, t);
        assert_eq!(stary.unwrap(), "ok nova=beef789");
        assert_eq!(pc.podpisany("zberac", w).unwrap().unwrap().0.verzia, "beef456", "ostala podpísaná");
        let _ = std::fs::remove_dir_all(&ds);
        let _ = std::fs::remove_dir_all(&dp);
    }

    /// H17: nastavenie služby sledovania pozretého cez slučku – PC ho uloží (okno), pri synchronizácii odovzdá
    /// serveru (len novšiu verziu), krabička (kód KORENÍ ako v KLÍČI) si ho vyžiada so svojou verziou; odobratie
    /// príde ako vyššia verzia; PC bez servera odpovedá krabičke sám. Token ani adresa nie sú v riadkoch denníka ani
    /// v priečinku MERANIA (servera aj PC); cudzí kľúč nedostane nič.
    #[test]
    fn h17_sledovanie_pc_server_krabicka() {
        use sklenik_korene::sledovanie::{self as ks, Prijate};
        const TOKEN: &str = "tajny-token-123";
        let (ds, dp, dn) = (docasny("h17-server"), docasny("h17-pc"), docasny("h17-nastavenie"));
        let (subor_servera, subor_pc) =
            (dn.join("server").join(sledovanie::SUBOR), dn.join("pc").join(sledovanie::SUBOR));
        let kluc = [17u8; 32];
        let hlasene = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let zberac = |koren: &std::path::Path, server: bool, subor: &std::path::Path| {
            let h = hlasene.clone();
            Arc::new(siet::Zberac {
                sklad: sklad::Sklad::novy(koren).unwrap(),
                ponuky: aktualizacia::Ponuky::novy(koren),
                kluc: Box::new(move || Some(kluc)),
                cas: || (2026, 12, 5, 12, 0, 0),
                hlas: Box::new(move |t| h.lock().unwrap().push(t.to_string())),
                server,
                server_nazive: Default::default(),
                spojenia: Default::default(),
                sledovanie: Some(subor.to_path_buf()),
                domov: Default::default(),
                tematicke: Default::default(),
                internet: Default::default(),
                nonce: Default::default(),
            })
        };
        let Some((a, _, p)) = na_slucke(zberac(&ds, true, &subor_servera)) else {
            eprintln!("slučka nie je dostupná – skúška vynechaná");
            return;
        };
        let server = SocketAddr::from((a, p));
        let t = Duration::from_secs(5);
        let identita = Sprava::nova()
            .s("zariadenie", "Raspberry Pi 5 Model B Rev 1.0")
            .s("mac", "2c:cf:67:00:00:06")
            .s("verzia", "h17h17a")
            .s("beh", "beh-h17");
        let mut n = 0u8;
        let mut krabicka = |adresa: SocketAddr, verzia: u64, k: [u8; 32]| {
            n += 1;
            let s =
                identita.clone().s("ziadost", ks::ZIADOST).s(sledovanie::POLE_VERZIE, &verzia.to_string());
            zber::poziadaj(adresa, &k, &[n; 12], &s, t).map(|b| ks::rozober_odpoved(&b).unwrap())
        };
        // server zatiaľ nič nemá
        assert_eq!(krabicka(server, 0, kluc).unwrap(), Prijate::Nezname);
        // PC: okno uloží nastavenie, synchronizácia ho odovzdá serveru (druhý raz už nič)
        let v1 = sledovanie::uloz_platne(&subor_pc, "sluzba.example", TOKEN, "").unwrap();
        let mut sv =
            synchronizacia::SietovyServer { adresa: server, kluc, nonce: synchronizacia::Nonce::default() };
        assert_eq!(sledovanie::posli_serveru(&mut sv, &subor_pc).unwrap(), Some(v1.popis()));
        assert_eq!(sledovanie::posli_serveru(&mut sv, &subor_pc).unwrap(), None);
        // krabička bez nastavenia dostane celé, s rovnakou verziou len verziu
        assert_eq!(krabicka(server, 0, kluc).unwrap(), Prijate::Nove(v1.clone()));
        assert_eq!(krabicka(server, v1.verzia, kluc).unwrap(), Prijate::BezZmeny(v1.verzia));
        assert!(krabicka(server, 0, [1; 32]).is_err(), "cudzí kľúč nedostane nič");
        // odobratie: vyššia verzia na serveri aj u krabičky
        let v2 = sledovanie::odober(&subor_pc).unwrap().unwrap();
        assert_eq!(sledovanie::posli_serveru(&mut sv, &subor_pc).unwrap(), Some(v2.popis()));
        let Prijate::Nove(o) = krabicka(server, v1.verzia, kluc).unwrap() else {
            panic!("odobratie neprišlo")
        };
        assert_eq!((o.verzia, o.sluzba()), (v2.verzia, None));
        // server neprijme staršiu verziu (napr. od staršieho PC) – nastav priamo
        let stara = ks::Nastavenie::platne(v1.verzia, "https://sluzba.example", TOKEN).unwrap();
        let r = zber::posli(
            server,
            &kluc,
            &[200; 12],
            &Sprava::nova().s("ziadost", ks::ZIADOST_NASTAV).s_obsahom(stara.do_textu().into_bytes()),
            t,
        )
        .unwrap();
        assert_eq!(ks::verzia_z_odpovede(&r), Some(v2.verzia));
        // PC bez servera (server nebeží) odpovedá krabičke sám zo svojho súboru; serverové žiadosti PC odmietne
        let pc = zberac(&dp, false, &subor_pc);
        let Some((a2, _, p2)) = na_slucke(pc) else { return };
        let pc_adresa = SocketAddr::from((a2, p2));
        assert_eq!(krabicka(pc_adresa, 0, kluc).unwrap(), Prijate::Nove(v2.clone()));
        let r =
            zber::posli(pc_adresa, &kluc, &[201; 12], &Sprava::nova().s("ziadost", ks::ZIADOST_VERZIA), t)
                .unwrap();
        assert!(r.starts_with("chyba"), "{r}");
        // token ani adresa nikde v riadkoch denníka a v priečinkoch MERANIA; súbory nastavenia mimo nich
        let riadky = hlasene.lock().unwrap().clone();
        assert!(riadky.iter().any(|r| r.contains("služba sledovania pozretého")), "{riadky:?}");
        for r in &riadky {
            assert!(!r.contains(TOKEN) && !r.contains("sluzba.example"), "{r}");
        }
        for koren in [&ds, &dp] {
            for c in synchronizacia::zoznam(koren).keys() {
                let obsah = std::fs::read(koren.join(c)).unwrap_or_default();
                let obsah = String::from_utf8_lossy(&obsah);
                assert!(!obsah.contains(TOKEN) && !obsah.contains("sluzba.example"), "{c}");
            }
        }
        assert!(!subor_servera.starts_with(&ds) && !subor_pc.starts_with(&dp));
        let _ = (std::fs::remove_dir_all(&ds), std::fs::remove_dir_all(&dp), std::fs::remove_dir_all(&dn));
    }

    /// R266: denník – riadok s dátumom hneď v súbore; príliš veľký sa presunie do staršieho. Vo WebAssembly
    /// (WASI) nie sú vlákna – vlákno okna sa nespustí, zberač tam nebeží.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn r266_dennik_zberaca() {
        let d = docasny("dennik");
        std::fs::create_dir_all(&d).unwrap();
        let cesta = d.join(DENNIK);
        let hlas = hlasatel(Some(cesta.clone()));
        hlas("prvý riadok");
        hlas("druhý riadok");
        let t = std::time::Instant::now();
        while !std::fs::read_to_string(&cesta).is_ok_and(|x| x.contains("druhý riadok")) {
            assert!(t.elapsed() < Duration::from_secs(5), "denník sa nezapísal");
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = std::fs::read_to_string(&cesta).unwrap();
        let r: Vec<&str> = text.lines().collect();
        assert_eq!(r.len(), 2);
        assert!(r[0].ends_with("  prvý riadok") && r[0].as_bytes()[4] == b'-' && r[0].as_bytes()[13] == b':');
        // H327: príliš veľký denník sa premenuje dátumom; starší odložený (aj starý `-stary.txt`) sa nikdy nezmaže
        std::fs::write(d.join("_dennik-zberaca-stary.txt"), "z minulosti").unwrap();
        let odlozene = |d: &std::path::Path| {
            let mut v: Vec<(String, u64)> = std::fs::read_dir(d)
                .unwrap()
                .flatten()
                .map(|e| (e.file_name().to_string_lossy().to_string(), e.metadata().unwrap().len()))
                .filter(|(m, _)| m.starts_with("_dennik-zberaca-2") || m.starts_with("_dennik-zberaca-1"))
                .collect();
            v.sort();
            v
        };
        for kolo in 1..=3usize {
            std::fs::write(&cesta, vec![b'a' + kolo as u8; DENNIK_NAJVIAC_B as usize + kolo]).unwrap();
            drop(otvor_dennik(&cesta));
            assert_eq!(std::fs::metadata(&cesta).unwrap().len(), 0, "nový denník začína prázdny");
            let o = odlozene(&d);
            assert_eq!(o.len(), kolo, "každý presun pridá súbor a žiadny nezmizne: {o:?}");
            assert!(o.iter().any(|(_, b)| *b == DENNIK_NAJVIAC_B + kolo as u64), "{o:?}");
        }
        assert_eq!(std::fs::read_to_string(d.join("_dennik-zberaca-stary.txt")).unwrap(), "z minulosti");
        // obsadené meno sa neprepíše – ďalší presun v tej istej sekunde dostane poradie
        let c = (2026, 12, 18, 20, 0, 0);
        assert_eq!(meno_stareho_dennika(c, 1), "_dennik-zberaca-2026-12-18_20-00-00.txt");
        std::fs::write(d.join(meno_stareho_dennika(c, 1)), "prvý").unwrap();
        std::fs::write(&cesta, "druhý").unwrap();
        assert_eq!(odloz_dennik(&cesta, c), Some(d.join("_dennik-zberaca-2026-12-18_20-00-00-2.txt")));
        assert_eq!(std::fs::read_to_string(d.join(meno_stareho_dennika(c, 1))).unwrap(), "prvý");
        assert_eq!(std::fs::read_to_string(d.join(meno_stareho_dennika(c, 2))).unwrap(), "druhý");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **Kanál aktualizácií u používateľa (H350, kontrola 25. 12. 2026) – nástroj vydania na skutočnom kóde:**
    /// `--kanal-vydanie` nad balíkom s menami ako skutočný `klic-aarch64` (hlboké priečinky, `_`, bodky, prázdny
    /// súbor) zapíše súbory vydania, stav a podpis. Výstup prejde posudkom krabičky (podpis, novšia verzia, veľkosť
    /// a BLAKE3 každého súboru pod menom súboru vydania); `--kanal-over` ho potvrdí a zmenený, skrátený alebo
    /// chýbajúci súbor aj zmenený stav odhalí. Tajný kľúč, ktorý nepatrí ku kľúču v programe, a dve cesty balíka
    /// s rovnakým menom súboru vydania sú chyba – nič sa nepodpíše. Skúšobný pár kľúčov vzniká až za behu.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá náhodu systému (/dev/urandom)")]
    fn kanal_vydanie_a_kontrola_ako_na_krabicke() {
        use sklenik_korene::{aktualizacia as balik, kanal};
        let d = docasny("kanal-vydanie");
        let (priecinok, von, kluce) = (d.join("klic-aarch64"), d.join("von"), d.join("kluce"));
        let subory: [(&str, Vec<u8>); 6] = [
            ("init", vec![7u8; 70_000]),
            ("usr/bin/hevc_meranie", b"HEVC".to_vec()),
            ("usr/lib/orchidea/lyra/libmpv.so.2", vec![1, 2, 3]),
            ("usr/lib/orchidea/moduly/kernel_2712/poradie.txt", b"modul=v3d\n".to_vec()),
            ("usr/share/orchidea/media.txt", b"# media\n".to_vec()),
            ("usr/share/orchidea/prazdny.txt", Vec::new()),
        ];
        for (cesta, data) in &subory {
            let p = cesta.split('/').fold(priecinok.clone(), |p, k| p.join(k));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        }
        let popis = balik::zbal_priecinok(&priecinok, "klic", "aarch64", "bbb2222", 2000).unwrap();
        let ochrana = crate::kluce::skusky::SKUSKA;
        crate::kluce::vytvor(&kluce, &ochrana).unwrap();
        let tajny = crate::kluce::nacitaj(&kluce, &ochrana).unwrap();
        let (p384, slhdsa) = tajny.verejne();
        let verejny = kanal::VerejneKluce { p384: &p384, slhdsa: &slhdsa };
        let argumenty = |von: &std::path::Path, volba: &[&str]| -> Vec<String> {
            [&kluce, &priecinok]
                .iter()
                .map(|p| p.display().to_string())
                .chain([von.display().to_string()])
                .chain(volba.iter().map(|k| k.to_string()))
                .collect()
        };
        prikaz_kanala_s("--kanal-vydanie", &argumenty(&von, &["skuska"]), &verejny, &ochrana).unwrap();
        // vo výstupe sú presne súbory vydania: súbory balíka pod menami bez priečinkov, stav a podpis – mená len
        // z písmen, číslic, bodky, pomlčky a podčiarkovníka (nič, čo by GitHub pri nahraní premenoval)
        let mut mena: Vec<String> = std::fs::read_dir(&von)
            .unwrap()
            .map(|z| z.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        mena.sort();
        assert_eq!(
            mena,
            [
                "klic-aarch64--init",
                "klic-aarch64--usr--bin--hevc_meranie",
                "klic-aarch64--usr--lib--orchidea--lyra--libmpv.so.2",
                "klic-aarch64--usr--lib--orchidea--moduly--kernel_2712--poradie.txt",
                "klic-aarch64--usr--share--orchidea--media.txt",
                "klic-aarch64--usr--share--orchidea--prazdny.txt",
                "stav-pouzivatel.podpis",
                "stav-pouzivatel.txt",
            ]
        );
        assert!(mena.iter().all(|m| m.bytes().all(|z| z.is_ascii_alphanumeric() || b"._-".contains(&z))));
        // krabička so staršou verziou vydanie prijme: podpis, novšia verzia, súbory pod menami súborov vydania
        let krabicka =
            kanal::Krabicka { arch: "aarch64", verzia: "aaa1111", cas: 1000, najvyssi_cas: 0, zlyhane: &[] };
        let stav = std::fs::read(von.join(kanal::STAV)).unwrap();
        let podpis = std::fs::read_to_string(von.join(kanal::PODPIS)).unwrap();
        let kanal::Posudok::Novsia(novy) = kanal::posud(&stav, Some(&podpis), &verejny, &krabicka) else {
            panic!("krabička vydanie neprijala");
        };
        assert_eq!(novy, popis);
        let mut z_vystupu = |meno: &str, _: usize| std::fs::read(von.join(meno)).map_err(|e| e.to_string());
        let st = kanal::stiahni_subory(&novy, &mut z_vystupu, &mut || true).unwrap();
        assert!(st.subory.iter().zip(&subory).all(|(stiahnuty, (_, data))| stiahnuty == data));
        assert_eq!(st.subory.len(), subory.len());
        // podpísaný stav je ten istý pre oba kanály (zo skúšky sa do stabilného len prenesie)
        let von_stabilny = d.join("von-stabilny");
        prikaz_kanala_s("--kanal-vydanie", &argumenty(&von_stabilny, &[]), &verejny, &ochrana).unwrap();
        assert_eq!(std::fs::read(von_stabilny.join(kanal::STAV)).unwrap(), stav);
        // kľúč vlastníka (v programe) skúšobné vydanie neprijme; nástroj s kľúčom programu skúšobný tajný kľúč odmietne
        let vlastnik = kanal::posud(&stav, Some(&podpis), kanal::VEREJNY_KLUC, &krabicka);
        assert!(matches!(vlastnik, kanal::Posudok::Odmietnuty(_)), "{vlastnik:?}");
        let von_cudzi = d.join("von-cudzi");
        let e = prikaz_kanala_s(
            "--kanal-vydanie",
            &argumenty(&von_cudzi, &[]),
            &orchidea_kryptografia::dvojpodpis::SKUSOBNE_KLUCE,
            &ochrana,
        )
        .unwrap_err();
        assert!(e.contains("iný tajný kľúč"), "{e}");
        assert!(!von_cudzi.join(kanal::STAV).exists() && !von_cudzi.join(kanal::PODPIS).exists());
        // program, do ktorého ešte nikto nedal verejné kľúče, to povie zrozumiteľne
        let prazdne = kanal::VerejneKluce { p384: "", slhdsa: "" };
        let e =
            prikaz_kanala_s("--kanal-vydanie", &argumenty(&von_cudzi, &[]), &prazdne, &ochrana).unwrap_err();
        assert!(e.contains("VEREJNE-KLUCE.TXT"), "{e}");
        // --kanal-over: v poriadku; zmenený, skrátený a chýbajúci súbor aj zmenený stav odhalí
        let over = |p: &std::path::Path| {
            prikaz_kanala_s("--kanal-over", &[p.display().to_string()], &verejny, &ochrana)
        };
        over(&von).unwrap();
        let init = von.join("klic-aarch64--init");
        let dobry = std::fs::read(&init).unwrap();
        let mut zly = dobry.clone();
        zly[5] ^= 1;
        std::fs::write(&init, &zly).unwrap();
        assert!(over(&von).unwrap_err().contains("BLAKE3"));
        std::fs::write(&init, &dobry[..100]).unwrap();
        assert!(over(&von).unwrap_err().contains("veľkosť"));
        std::fs::remove_file(&init).unwrap();
        assert!(over(&von).unwrap_err().contains("klic-aarch64--init"));
        std::fs::write(&init, &dobry).unwrap();
        over(&von).unwrap();
        let zmeneny = String::from_utf8(stav.clone()).unwrap().replace("cas=2000", "cas=2001");
        std::fs::write(von.join(kanal::STAV), zmeneny).unwrap();
        assert!(over(&von).unwrap_err().contains("✗"));
        // stav len s nastaveniami na diaľku (H360): podpis sedí, balík nie je
        let len_nastavenia = d.join("len-nastavenia");
        std::fs::create_dir_all(&len_nastavenia).unwrap();
        let mut n = kanal::NastaveniaKanala { cas: 1_797_900_000, ..Default::default() };
        n.hodnoty.insert("hlasenia_suhrn_dni".into(), "2".into());
        let s = kanal::stav_s_nastaveniami(None, &n);
        std::fs::write(
            len_nastavenia.join(kanal::PODPIS),
            kanal::podpis(&tajny, s.as_bytes(), &[0; 16]).unwrap(),
        )
        .unwrap();
        std::fs::write(len_nastavenia.join(kanal::STAV), s).unwrap();
        assert_eq!(over_vydanie_kanala(&len_nastavenia, &verejny), Ok((None, 1)));
        // dve cesty balíka s rovnakým menom súboru vydania („/“ → „--“) → chyba, nič sa nepodpíše
        std::fs::create_dir_all(priecinok.join("usr").join("x")).unwrap();
        std::fs::write(priecinok.join("usr").join("x").join("y"), b"1").unwrap();
        std::fs::write(priecinok.join("usr").join("x--y"), b"2").unwrap();
        balik::zbal_priecinok(&priecinok, "klic", "aarch64", "ccc3333", 3000).unwrap();
        let von_kolizia = d.join("von-kolizia");
        // čas zostavenia v budúcnosti sa nepodpíše (krabičky by potom odmietali správne vydania)
        let buducnost = d.join("buducnost");
        std::fs::create_dir_all(&buducnost).unwrap();
        std::fs::write(buducnost.join("init"), b"K").unwrap();
        balik::zbal_priecinok(&buducnost, "klic", "aarch64", "ddd4444", unix_s() + 10 * 86_400).unwrap();
        let a = [&kluce, &buducnost, &von_kolizia].map(|p| p.display().to_string());
        let e = prikaz_kanala_s("--kanal-vydanie", &a, &verejny, &ochrana).unwrap_err();
        assert!(e.contains("v budúcnosti"), "{e}");
        let e = prikaz_kanala_s("--kanal-vydanie", &argumenty(&von_kolizia, &[]), &verejny, &ochrana)
            .unwrap_err();
        assert!(e.contains("rovnaké meno") && e.contains("klic-aarch64--usr--x--y"), "{e}");
        assert!(!von_kolizia.join(kanal::STAV).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **Nácvik vydania kanála so skúšobným kľúčom** (ručne – celá cesta nanečisto bez tajných kľúčov vlastníka):
    /// ten istý kód ako `orchidea-zberac --kanal-vydanie`, len kľúče sú **verejné skúšobné** (`docs/dvojpodpis.md`)
    /// a hotové vydanie sa overí nimi (program sám berie vždy kľúče kanála zostavené v ňom). Výstup obslúži
    /// `nastroje/kanal_github_rozhodca.py server` a stiahne skúška klienta `kanal_proti_serveru` (`sklenik-klic`) s
    /// `ORCHIDEA_KANAL_KLUC` z výpisu tejto skúšky.
    ///
    /// Premenné prostredia: `ORCHIDEA_KANAL_BALIK` (priečinok balíka s `popis.txt`), `ORCHIDEA_KANAL_VYSTUP`
    /// (výstupný priečinok); bez nich sa skúška preskočí.
    #[test]
    #[ignore = "ručný nácvik: ORCHIDEA_KANAL_BALIK, _VYSTUP – cargo test -p sklenik-zberac -- --ignored kanal_nacvik_vydania"]
    fn kanal_nacvik_vydania() {
        use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let (Some(balik), Some(von)) = (env("ORCHIDEA_KANAL_BALIK"), env("ORCHIDEA_KANAL_VYSTUP")) else {
            println!("KANAL_NACVIK preskočený – chýbajú premenné prostredia");
            return;
        };
        let ochrana = crate::kluce::skusky::SKUSKA;
        let d = docasny("kanal-nacvik");
        std::fs::create_dir_all(&d).unwrap();
        crate::kluce::uloz(&d, &TajneKluce::z_nahody(&SKUSOBNE_SEMENO), &ochrana).unwrap();
        let a = [d.display().to_string(), balik, von.clone(), "skuska".into()];
        prikaz_kanala_s("--kanal-vydanie", &a, &SKUSOBNE_KLUCE, &ochrana).unwrap();
        prikaz_kanala_s("--kanal-over", &[von], &SKUSOBNE_KLUCE, &ochrana).unwrap();
        println!("ORCHIDEA_KANAL_KLUC={},{}", SKUSOBNE_KLUCE.p384, SKUSOBNE_KLUCE.slhdsa);
        let _ = std::fs::remove_dir_all(&d);
    }
}

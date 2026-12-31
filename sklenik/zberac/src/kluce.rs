//! **H500 – tajné kľúče vydavateľa na počítači vlastníka**: tvorba, uloženie, záloha na USB a obnova.
//!
//! - `--kanal-kluce <priečinok KLUCE>` – vytvorí oba páry (ECDSA P-384 a SLH-DSA). Tajnú časť uloží do
//!   [`SUBOR_TAJNYCH`] chránenú systémom Windows (DPAPI – otvorí ju len ten istý používateľ na tom istom počítači),
//!   verejné kľúče vypíše a uloží do [`SUBOR_VEREJNYCH`]. **Existujúce kľúče nikdy neprepíše** – len ich ukáže.
//! - `--kluce-zaloha <cieľ na USB> [priečinok KLUCE]` – heslo si vypýta v okne konzoly (nezobrazuje sa, dvakrát, aspoň
//!   [`HESLO_NAJMENEJ`] znakov) a zapíše nový súbor zálohy; hneď ho z cieľa prečíta, otvorí a porovná.
//! - `--kluce-obnova <súbor zálohy> <priečinok KLUCE>` – na novom počítači z hesla obnoví [`SUBOR_TAJNYCH`]. Starý
//!   súbor, ktorý tento počítač neotvorí alebo je poškodený, premenuje ([`odloz`]) – **nikdy ho nezmaže**.
//!
//! - `--kluce-odtlacok [priečinok KLUCE]` – vypíše odtlačok verejných kľúčov zostavených v programe a porovná ho
//!   s [`SUBOR_VEREJNYCH`], keď tam je (H503). Tajné kľúče nečíta.
//!
//! **Tvar zálohy** (text, konce riadkov LF): komentáre `#`, potom presne riadky `format=`, `kdf=pbkdf2-hmac-sha256`,
//! `kroky=`, `sol=` (32 B), `nonce=` (12 B), `odtlacok=` (verejných kľúčov), `data=` – všetko šestnástkovo. Kľúč
//! AES-256 = PBKDF2-HMAC-SHA-256(heslo v UTF-8, soľ, kroky); `data` = šifra ‖ značka AES-256-GCM, AAD sú riadky
//! `format=` … `odtlacok=` aj s koncami riadkov (zmenený počet krokov či soľ sa teda pozná). Vnútri je text s riadkami
//! `<meno>=<šestnástkovo>`:
//!
//! - `kanal=` (48 B P-384 ‖ 64 B SLH-DSA) – vždy;
//! - `krabicka-<pseudonym>=` – text kľúča hlásení každej krabičky z `KLUCE\krabicky` (H503);
//! - `subor-<meno>=` – obsah súborov relé z [`SUBORY_RELE`], ktoré v `KLUCE` sú (H503).
//!
//! Neznáme položky sa pri obnove preskočia; staršia záloha má len `kanal=`. Obnova vráti, čo chýba, a **nič platné
//! neprepíše**.
//!
//! Tajné hodnoty sa nikdy nevypisujú, chyby ich neobsahujú a po použití sa prepíšu nulami.

use orchidea_kryptografia::aes::AesGcm;
use orchidea_kryptografia::dvojpodpis::{self, NAHODA_KLUCOV_B, TajneKluce, VerejneKluce};
use orchidea_kryptografia::{pbkdf2, rovnake, zotri};
use sklenik_korene::hlasenia::{KlucKrabicky, je_pseudonym, kluce_pc, rele};
use sklenik_korene::kanal;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod windows;

/// Tajné kľúče v priečinku kľúčov (obsah chráni Windows).
pub const SUBOR_TAJNYCH: &str = "kanal-tajne-kluce.dpapi";
/// Verejné kľúče – jediný súbor z priečinka kľúčov, ktorý smie von.
pub const SUBOR_VEREJNYCH: &str = "VEREJNE-KLUCE.TXT";
/// Najkratšie heslo zálohy v znakoch.
pub const HESLO_NAJMENEJ: usize = 12;
/// Kroky PBKDF2 novej zálohy (asi sekunda na počítači).
const KROKY: u32 = 1_000_000;
/// Medze počtu krokov pri obnove (slabšia ani nezmyselne pomalá záloha sa neotvorí).
const KROKY_OD: u32 = 600_000;
const KROKY_DO: u32 = 20_000_000;
const FORMAT: &str = "orchidea-zaloha-klucov-1";
const KDF: &str = "pbkdf2-hmac-sha256";
/// Meno položky kľúčov kanála vnútri zálohy.
const POLOZKA_KANAL: &str = "kanal";
/// Začiatok mena položky kľúča krabičky (za ním pseudonym).
const POLOZKA_KRABICKY: &str = "krabicka-";
/// Začiatok mena položky súboru z priečinka kľúčov (za ním meno súboru).
const POLOZKA_SUBORU: &str = "subor-";
/// Súbory relé hlásení, ktoré idú do zálohy, keď v priečinku kľúčov sú.
const SUBORY_RELE: [&str; 3] = [rele::SUBOR_RELE, rele::SUBOR_CITACI, rele::SUBOR_REGISTRACNY];
/// Najväčší z nich (väčší nie je súbor relé).
const SUBOR_RELE_NAJVIAC_B: usize = 8192;

/// Program zostavený skôr, ako do neho vlákno A dalo verejné kľúče.
pub const PROGRAM_BEZ_KLUCOV: &str = "tento program ešte nemá verejné kľúče kanála – pošli vláknu A súbor \
     VEREJNE-KLUCE.TXT a počkaj na novú verziu zberača";

type Volanie = fn(&[u8]) -> io::Result<Vec<u8>>;

/// Ochrana tajného súboru na počítači.
#[derive(Debug, Clone, Copy)]
pub struct Ochrana {
    pub chran: Volanie,
    pub otvor: Volanie,
}

/// DPAPI – len Windows; inde chyba (tajné kľúče sa bez ochrany neuložia).
#[cfg(windows)]
pub const SYSTEM: Ochrana = Ochrana { chran: windows::chran, otvor: windows::otvor };
#[cfg(not(windows))]
pub const SYSTEM: Ochrana = Ochrana { chran: len_windows, otvor: len_windows };

#[cfg(not(windows))]
fn len_windows(_: &[u8]) -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "tajné kľúče vie chrániť len Windows – spusti to na počítači",
    ))
}

/// Heslo z konzoly bez zobrazenia (argument je výzva).
pub type Heslo<'a> = dyn FnMut(&str) -> io::Result<String> + 'a;

#[cfg(windows)]
fn heslo_z_konzoly(vyzva: &str) -> io::Result<String> {
    windows::heslo(vyzva)
}
#[cfg(not(windows))]
fn heslo_z_konzoly(_: &str) -> io::Result<String> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "heslo sa zadáva len vo Windows"))
}

// ---- pomôcky ----

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn z_hex(t: &str) -> Option<Vec<u8>> {
    if !t.len().is_multiple_of(2) || !t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect()
}

fn vymaz_text(t: String) {
    zotri(&mut t.into_bytes());
}

/// Náhodné bajty zo systému.
pub fn nahoda<const D: usize>() -> Result<[u8; D], String> {
    let mut v = orchidea_siet::http::nahoda_jadra(D).map_err(|e| format!("náhoda systému: {e}"))?;
    let n = v.as_slice().try_into().map_err(|_| "náhoda systému: krátka".to_string());
    zotri(&mut v);
    n
}

/// Je priečinok v repozitári git? Tajné kľúče ani vydania tam nepatria.
pub fn v_repozitari(p: &Path) -> bool {
    fs::canonicalize(p).ok().is_some_and(|p| p.ancestors().any(|a| a.join(".git").exists()))
}

/// Nový súbor – existujúci sa **nikdy** neprepíše; po zápise sa prečíta a porovná.
fn novy_subor(cesta: &Path, obsah: &[u8]) -> Result<(), String> {
    let chyba = |e: io::Error| format!("{}: {e}", cesta.display());
    let mut m = fs::OpenOptions::new();
    m.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut m, 0o600);
    let mut f = m.open(cesta).map_err(chyba)?;
    let r = f.write_all(obsah).and_then(|()| f.sync_all());
    drop(f);
    let citane = r.and_then(|()| fs::read(cesta));
    match citane {
        Ok(c) if c == obsah => Ok(()),
        // súbor sme práve vytvorili my – nedopísaný neostane
        r => {
            let _ = fs::remove_file(cesta);
            Err(r.map_or_else(chyba, |_| format!("{}: po zápise sa prečítal inak", cesta.display())))
        }
    }
}

/// Riadok `meno=hodnota` z textu (bez komentárov).
fn pole<'a>(t: &'a str, meno: &str) -> Option<&'a str> {
    t.lines().find_map(|r| r.strip_prefix(meno)?.strip_prefix('=').map(str::trim_end))
}

// ---- tajné a verejné kľúče v priečinku ----

/// Cesta k tajným kľúčom: priečinok kľúčov alebo priamo súbor.
fn cesta_tajnych(p: &Path) -> PathBuf {
    if p.is_dir() { p.join(SUBOR_TAJNYCH) } else { p.to_path_buf() }
}

/// Prečo sa tajné kľúče nenačítali (texty sú bez obsahu súboru).
#[derive(Debug)]
enum Nenacitane {
    /// súbor sa nedá prečítať (nie je, zamknutý, bez práv)
    Citanie(String),
    /// Windows obsah neotvoril – iný používateľ, iný počítač, nová inštalácia
    Neotvorene(String),
    /// nedopísaný alebo zmenený súbor
    Poskodene(&'static str),
}

/// [`nacitaj`] s rozlíšenou príčinou.
fn nacitaj_subor(c: &Path, o: &Ochrana) -> Result<TajneKluce, Nenacitane> {
    use Nenacitane::{Citanie, Neotvorene, Poskodene};
    let t = fs::read(c).map_err(|e| Citanie(e.to_string()))?;
    let t = String::from_utf8(t).map_err(|_| Poskodene("nie je to súbor tajných kľúčov kanála"))?;
    let blok = pole(&t, "dpapi")
        .and_then(z_hex)
        .filter(|b| !b.is_empty())
        .ok_or(Poskodene("nie je to súbor tajných kľúčov kanála alebo je nedopísaný"))?;
    let mut b = (o.otvor)(&blok).map_err(|e| Neotvorene(e.to_string()))?;
    let k = TajneKluce::z_bajtov(&b);
    zotri(&mut b);
    let k = k.ok_or(Poskodene("obsah je poškodený"))?;
    if pole(&t, "odtlacok") != Some(k.odtlacok().as_str()) {
        return Err(Poskodene("odtlačok nesedí – súbor je poškodený"));
    }
    Ok(k)
}

/// Tajné kľúče zo súboru [`SUBOR_TAJNYCH`] (`cesta` = súbor alebo priečinok kľúčov).
pub fn nacitaj(cesta: &Path, o: &Ochrana) -> Result<TajneKluce, String> {
    let c = cesta_tajnych(cesta);
    nacitaj_subor(&c, o).map_err(|e| {
        let e = match e {
            Nenacitane::Citanie(e) => e,
            Nenacitane::Neotvorene(e) => format!(
                "Windows kľúče neotvoril – vytvoril ich iný používateľ alebo iný počítač? ({e}) {OBNOV_ZO_ZALOHY}"
            ),
            Nenacitane::Poskodene(e) => format!("{e}. {}", co_s_poskodenym(&c)),
        };
        format!("{}: {e}", c.display())
    })
}

/// Rada pri kľúčoch, ktoré sa nedajú použiť.
const OBNOV_ZO_ZALOHY: &str = "Obnov ich zo zálohy na USB: spusti KLUCE-OBNOVA.bat – tento súbor sám odloží pod iným \
     menom, nič nezmaže.";

/// Čo má človek urobiť s poškodeným súborom tajných kľúčov: kým nevznikli verejné kľúče, tvorba sa nedokončila a kľúče
/// ešte nikto nepoužíva – stačia nové.
fn co_s_poskodenym(tajny: &Path) -> String {
    if tajny.with_file_name(SUBOR_VEREJNYCH).symlink_metadata().is_ok() {
        return OBNOV_ZO_ZALOHY.into();
    }
    format!(
        "Vytváranie kľúčov sa asi prerušilo (vypnutý počítač?). Ak si z týchto kľúčov ešte neposlal {SUBOR_VEREJNYCH} \
         vláknu A, nikto ich nepoužíva: premenuj súbor {SUBOR_TAJNYCH} na {SUBOR_TAJNYCH}.stary a spusti \
         KLUCE-VYTVORIT.bat znova. Ak už máš zálohu na USB, spusti radšej KLUCE-OBNOVA.bat."
    )
}

/// Premenuje súbor, ktorý sa nedá otvoriť, na `<meno>.neotvoritelny-RRRR-MM-DD_hh-mm-ss` (keď také meno už je, pridá
/// poradie). **Nič nemaže ani neprepisuje.** Vráti nové meno.
fn odloz(subor: &Path, cas: crate::sklad::Cas) -> Result<String, String> {
    let meno = subor.file_name().unwrap_or_default().to_string_lossy();
    let zaklad = format!(
        "{meno}.neotvoritelny-{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        cas.0, cas.1, cas.2, cas.3, cas.4, cas.5
    );
    let volne = (1..100)
        .map(|i| if i == 1 { zaklad.clone() } else { format!("{zaklad}-{i}") })
        .find(|m| subor.with_file_name(m).symlink_metadata().is_err());
    let nove = volne.ok_or_else(|| format!("{}: nedá sa odložiť", subor.display()))?;
    fs::rename(subor, subor.with_file_name(&nove))
        .map_err(|e| format!("{} sa nedá premenovať: {e}", subor.display()))?;
    Ok(nove)
}

fn text_verejnych(k: &TajneKluce) -> String {
    let (p384, slhdsa) = k.verejne();
    format!(
        "# ORCHIDEA – VEREJNÉ kľúče vydavateľa aktualizácií (H500). Tento súbor NIE JE tajný.\n\
         # Pošli ho vláknu A – hodnoty idú do sklenik/korene/src/kanal.rs (VEREJNY_KLUC).\n\
         odtlacok={}\np384={p384}\nslhdsa={slhdsa}\n",
        k.odtlacok()
    )
}

/// Uloží kľúče do priečinka `d` (len keď tam žiadne nie sú), prečíta ich späť a skúšobne podpíše a overí.
pub fn uloz(d: &Path, k: &TajneKluce, o: &Ochrana) -> Result<(), String> {
    let mut b = k.do_bajtov();
    let blok = (o.chran)(&b).map_err(|e| format!("ochrana kľúčov: {e}"));
    let cesta = d.join(SUBOR_TAJNYCH);
    let r = blok.and_then(|blok| {
        novy_subor(
            &cesta,
            format!(
                "# ORCHIDEA – TAJNÉ kľúče vydavateľa aktualizácií (H500), chránené systémom Windows.\n\
                 # Otvorí ich len tento používateľ na tomto počítači. Nikam ich neposielaj; zálohu na USB robí\n\
                 # KLUCE-ZALOHA.bat (heslo). Bez zálohy sa po poruche počítača nedajú obnoviť.\n\
                 odtlacok={}\ndpapi={}\n",
                k.odtlacok(),
                hex(&blok)
            )
            .as_bytes(),
        )
    });
    let r = r.and_then(|()| {
        let mut spat = nacitaj(&cesta, o)?.do_bajtov();
        let zhoda = rovnake(&spat, &b);
        zotri(&mut spat);
        if zhoda { Ok(()) } else { Err(format!("{}: prečítané kľúče sa líšia", cesta.display())) }
    });
    zotri(&mut b);
    r?;
    // skúšobný podpis celou cestou
    let (p384, slhdsa) = k.verejne();
    let t =
        k.podpis("ORCHIDEA skuska klucov", b"skuska", &nahoda()?).ok_or("skúšobný podpis sa nepodaril")?;
    dvojpodpis::over(&VerejneKluce { p384: &p384, slhdsa: &slhdsa }, "ORCHIDEA skuska klucov", b"skuska", &t)
        .map_err(|e| format!("skúšobný podpis: {e}"))
}

/// Je v priečinku súbor verejných kľúčov k `k`? Súbor s inými kľúčmi je chyba (neprepisuje sa).
fn ma_verejne(d: &Path, k: &TajneKluce) -> Result<bool, String> {
    let cesta = d.join(SUBOR_VEREJNYCH);
    let text = text_verejnych(k);
    match fs::read_to_string(&cesta) {
        Ok(t) if ["p384", "slhdsa"].iter().all(|m| pole(&t, m) == pole(&text, m)) => Ok(true),
        Ok(_) => Err(format!("{} už je a má iné kľúče – neprepisujem ho", cesta.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", cesta.display())),
    }
}

/// Uloží verejné kľúče, keď tam ešte nie sú.
fn uloz_verejne(d: &Path, k: &TajneKluce) -> Result<(), String> {
    if ma_verejne(d, k)? {
        return Ok(());
    }
    novy_subor(&d.join(SUBOR_VEREJNYCH), text_verejnych(k).as_bytes())
}

/// `--kanal-kluce`: vytvorí kľúče, alebo ukáže existujúce. Vráti text pre človeka (len verejné údaje).
pub fn vytvor(priecinok: &Path, o: &Ochrana) -> Result<String, String> {
    fs::create_dir_all(priecinok).map_err(|e| format!("{}: {e}", priecinok.display()))?;
    if v_repozitari(priecinok) {
        return Err(format!("{} je v repozitári git – tajné kľúče tam nesmú byť", priecinok.display()));
    }
    let tajny = priecinok.join(SUBOR_TAJNYCH);
    let boli = tajny.symlink_metadata().is_ok();
    let k = if boli {
        nacitaj(&tajny, o)?
    } else {
        if priecinok.join(SUBOR_VEREJNYCH).symlink_metadata().is_ok() {
            return Err(format!(
                "v {} je {SUBOR_VEREJNYCH}, ale tajné kľúče chýbajú – obnov ich zo zálohy (KLUCE-OBNOVA.bat); nové by \
                 krabičky neprijali",
                priecinok.display()
            ));
        }
        let mut n = nahoda::<NAHODA_KLUCOV_B>()?;
        let k = TajneKluce::z_nahody(&n);
        zotri(&mut n);
        uloz(priecinok, &k, o)?;
        k
    };
    uloz_verejne(priecinok, &k)?;
    let (p384, slhdsa) = k.verejne();
    Ok(format!(
        "{}\ntajné kľúče:   {} (chráni ich Windows)\nverejné kľúče: {}\n\nodtlačok {}\np384={p384}\nslhdsa={slhdsa}",
        if boli {
            "Kľúče už existujú – nič sa nezmenilo."
        } else {
            "Kľúče sú vytvorené a skúšobný podpis sedí."
        },
        tajny.display(),
        priecinok.join(SUBOR_VEREJNYCH).display(),
        k.odtlacok()
    ))
}

// ---- záloha ----

/// Kľúč AES-256 z hesla; po použití sa prepíše nulami.
fn aes_z_hesla(heslo: &str, sol: &[u8], kroky: u32) -> Option<AesGcm> {
    let mut k = [0u8; 32];
    pbkdf2::pbkdf2_sha256(heslo.as_bytes(), sol, kroky, &mut k);
    let a = AesGcm::novy(&k);
    zotri(&mut k);
    a
}

/// Obsah zálohy okrem kľúčov kanála: kľúče krabičiek a súbory relé (po použití sa prepíšu nulami).
#[derive(Default)]
struct Ostatne {
    /// (pseudonym, text kľúča)
    krabicky: Vec<(String, Vec<u8>)>,
    /// (meno z [`SUBORY_RELE`], obsah)
    subory: Vec<(String, Vec<u8>)>,
}

impl Drop for Ostatne {
    fn drop(&mut self) {
        self.krabicky.iter_mut().chain(&mut self.subory).for_each(|(_, b)| zotri(b));
    }
}

impl Ostatne {
    /// Z priečinka kľúčov; druhé je, čo sa prečítať nedalo (vety bez tajomstva).
    fn z_priecinka(kluce: &Path) -> (Ostatne, Vec<String>) {
        let (mut v, mut chyby) = (Ostatne::default(), Vec::new());
        let krabicky = kluce.join(kluce_pc::PRIECINOK_KRABICIEK);
        for p in rele::pseudonymy(&krabicky) {
            match kluce_pc::nacitaj(&krabicky, &p) {
                Ok(Some(k)) => v.krabicky.push((p, k.do_textu())),
                Ok(None) => {}
                Err(e) => chyby.push(e),
            }
        }
        for m in SUBORY_RELE {
            match fs::read(kluce.join(m)) {
                Ok(b) if b.len() <= SUBOR_RELE_NAJVIAC_B => v.subory.push((m.into(), b)),
                Ok(_) => chyby.push(format!("{m}: súbor je priveľký")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => chyby.push(format!("{m}: {e}")),
            }
        }
        (v, chyby)
    }

    /// Z otvoreného textu zálohy; neznáme a nečitateľné položky sa preskočia – kľúče kanála sa obnovia aj bez nich.
    fn z_textu(t: &str) -> Ostatne {
        let mut v = Ostatne::default();
        for (meno, hodnota) in t.lines().filter_map(|r| r.split_once('=')) {
            let Some(b) = z_hex(hodnota) else { continue };
            if let Some(p) = meno.strip_prefix(POLOZKA_KRABICKY).filter(|p| je_pseudonym(p)) {
                v.krabicky.push((p.into(), b));
            } else if let Some(m) = meno.strip_prefix(POLOZKA_SUBORU).filter(|m| SUBORY_RELE.contains(m)) {
                v.subory.push((m.into(), b));
            }
        }
        v
    }

    fn popis(&self) -> String {
        format!("kľúče krabičiek: {}, súbory relé: {}", self.krabicky.len(), self.subory.len())
    }
}

/// Otvorený text zálohy. Miesto sa vyhradí naraz, aby po zväčšovaní neostali v pamäti kópie.
fn text_zalohy(k: &TajneKluce, o: &Ostatne) -> Vec<u8> {
    let mut kanal = k.do_bajtov();
    let mut polozky: Vec<(String, &[u8])> = vec![(POLOZKA_KANAL.into(), &kanal)];
    polozky.extend(o.krabicky.iter().map(|(p, b)| (format!("{POLOZKA_KRABICKY}{p}"), b.as_slice())));
    polozky.extend(o.subory.iter().map(|(m, b)| (format!("{POLOZKA_SUBORU}{m}"), b.as_slice())));
    let mut v =
        Vec::with_capacity(polozky.iter().map(|(m, b)| m.len() + 2 * b.len() + 2).sum::<usize>() + 16);
    for (m, b) in polozky {
        v.extend_from_slice(m.as_bytes());
        v.push(b'=');
        v.extend(
            b.iter().flat_map(|x| [x >> 4, x & 15]).map(|c| if c < 10 { b'0' + c } else { b'a' + c - 10 }),
        );
        v.push(b'\n');
    }
    zotri(&mut kanal);
    v
}

/// Text zálohy (tvar v opise modulu).
fn zasifruj_zalohu(
    k: &TajneKluce,
    ostatne: &Ostatne,
    heslo: &str,
    sol: &[u8; 32],
    nonce: &[u8; 12],
    kroky: u32,
) -> Option<String> {
    let mut data = text_zalohy(k, ostatne);
    let hlavicka = format!(
        "format={FORMAT}\nkdf={KDF}\nkroky={kroky}\nsol={}\nnonce={}\nodtlacok={}\n",
        hex(sol),
        hex(nonce),
        k.odtlacok()
    );
    let znacka = aes_z_hesla(heslo, sol, kroky)?.zasifruj(nonce, hlavicka.as_bytes(), &mut data);
    Some(format!(
        "# ORCHIDEA – ZÁLOHA TAJNÝCH KĽÚČOV (H500), zašifrovaná heslom. Bez hesla ju neotvorí nikto.\n\
         # Obnova: pretiahni tento súbor myšou na KLUCE-OBNOVA.bat (v priečinku KLUCE vedľa ZBER_MERANI).\n\
         # V príkazovom riadku vždy so start /wait, inak sa heslo pomýli:\n\
         # start /wait \"\" orchidea-zberac.exe --kluce-obnova \"<tento súbor>\" \"<priečinok KLUCE>\"\n\
         {hlavicka}data={}{}\n",
        hex(&data),
        hex(&znacka)
    ))
}

/// Rozobratá záloha bez tajomstva.
struct Zaloha {
    hlavicka: String,
    kroky: u32,
    sol: Vec<u8>,
    nonce: [u8; 12],
    odtlacok: String,
    data: Vec<u8>,
}

/// Prísny rozbor: po komentároch presne sedem riadkov v danom poradí. (CRLF sa prijme – súbor mohol prejsť editorom.)
fn rozober_zalohu(t: &str) -> Result<Zaloha, String> {
    let riadky: Vec<&str> = t.lines().filter(|r| !r.is_empty() && !r.starts_with('#')).collect();
    let mena = ["format", "kdf", "kroky", "sol", "nonce", "odtlacok", "data"];
    let h: Vec<&str> =
        riadky.iter().zip(mena).filter_map(|(r, m)| r.strip_prefix(m)?.strip_prefix('=')).collect();
    let [format, kdf, kroky, sol, nonce, odtlacok, data] = h[..] else {
        return Err("nie je to záloha kľúčov ORCHIDEE alebo je poškodená".into());
    };
    if riadky.len() != mena.len() || format != FORMAT || kdf != KDF {
        return Err("záloha má neznámy tvar (novší program?)".into());
    }
    let kroky =
        kroky.parse().ok().filter(|k| (KROKY_OD..=KROKY_DO).contains(k)).ok_or("neprípustný počet krokov")?;
    let (Some(sol), Some(nonce), Some(data)) = (z_hex(sol), z_hex(nonce), z_hex(data)) else {
        return Err("záloha je poškodená (zlé znaky)".into());
    };
    Ok(Zaloha {
        hlavicka: riadky[..6].iter().map(|r| format!("{r}\n")).collect(),
        kroky,
        nonce: nonce.try_into().map_err(|_| "záloha je poškodená (nonce)")?,
        sol,
        odtlacok: odtlacok.to_string(),
        data,
    })
}

/// Otvorí zálohu heslom. `Ok(None)` = zlé heslo (alebo zmenený súbor).
fn otvor_zalohu(z: &Zaloha, heslo: &str) -> Result<Option<(TajneKluce, Ostatne)>, String> {
    let (mut data, znacka) =
        z.data.split_last_chunk::<16>().map(|(d, z)| (d.to_vec(), *z)).ok_or("záloha je krátka")?;
    let aes = aes_z_hesla(heslo, &z.sol, z.kroky).ok_or("šifra")?;
    if aes.desifruj(&z.nonce, z.hlavicka.as_bytes(), &mut data, &znacka).is_err() {
        return Ok(None);
    }
    let kluce = std::str::from_utf8(&data).ok().and_then(|t| {
        let mut b = pole(t, POLOZKA_KANAL).and_then(z_hex)?;
        let k = TajneKluce::z_bajtov(&b);
        zotri(&mut b);
        Some((k?, Ostatne::z_textu(t)))
    });
    zotri(&mut data);
    match kluce {
        Some(k) if k.0.odtlacok() == z.odtlacok => Ok(Some(k)),
        _ => Err("záloha sa otvorila, ale kľúče v nej nie sú v poriadku".into()),
    }
}

/// Nové heslo zálohy: dvakrát rovnaké, aspoň [`HESLO_NAJMENEJ`] znakov; tri pokusy.
fn nove_heslo(heslo: &mut Heslo<'_>) -> Result<String, String> {
    for _ in 0..3 {
        let a = heslo(&format!("Heslo zálohy (aspoň {HESLO_NAJMENEJ} znakov, pri písaní sa nezobrazuje): "))
            .map_err(|e| format!("heslo: {e}"))?;
        if a.chars().count() < HESLO_NAJMENEJ {
            println!("Heslo je krátke – má mať aspoň {HESLO_NAJMENEJ} znakov. Skús znova.");
            vymaz_text(a);
            continue;
        }
        let b = heslo("To isté heslo ešte raz: ").map_err(|e| format!("heslo: {e}"))?;
        let zhoda = rovnake(a.as_bytes(), b.as_bytes());
        vymaz_text(b);
        if zhoda {
            return Ok(a);
        }
        println!("Heslá sa líšia. Skús znova.");
        vymaz_text(a);
    }
    Err("heslo sa trikrát nepodarilo zadať – záloha nevznikla".into())
}

/// Koreň disku cesty (`E:` vo Windows); inde `None`.
fn disk(p: &Path) -> Option<std::ffi::OsString> {
    match fs::canonicalize(p).ok()?.components().next()? {
        std::path::Component::Prefix(d) => Some(d.as_os_str().to_ascii_lowercase()),
        _ => None,
    }
}

/// Záloha na tom istom disku ako kľúče by pri poruche disku zmizla s nimi (mimo Windows sa disky nerozlišujú).
fn over_disk(ciel: &Path, kluce: &Path) -> Result<(), String> {
    match (disk(ciel), disk(kluce)) {
        (Some(a), Some(b)) if a == b => {
            Err("cieľ je na tom istom disku ako kľúče – záloha patrí na USB kľúč".into())
        }
        _ => Ok(()),
    }
}

/// `--kluce-zaloha`: zašifruje kľúče vydavateľa, kľúče krabičiek a súbory relé z priečinka `kluce` heslom do nového
/// súboru v `ciel` (na inom disku) a skúšobne ho otvorí.
pub fn zalohuj(
    ciel: &Path,
    kluce: &Path,
    o: &Ochrana,
    heslo: &mut Heslo<'_>,
    cas: crate::sklad::Cas,
) -> Result<String, String> {
    fs::create_dir_all(ciel).map_err(|e| format!("{}: {e}", ciel.display()))?;
    over_disk(ciel, kluce)?;
    zalohuj_do(ciel, kluce, o, heslo, cas)
}

/// [`zalohuj`] bez kontroly disku (skúšky majú len jeden disk).
fn zalohuj_do(
    ciel: &Path,
    kluce: &Path,
    o: &Ochrana,
    heslo: &mut Heslo<'_>,
    cas: crate::sklad::Cas,
) -> Result<String, String> {
    let k = nacitaj(kluce, o)?;
    fs::create_dir_all(ciel).map_err(|e| format!("{}: {e}", ciel.display()))?;
    if v_repozitari(ciel) {
        return Err(format!("{} je v repozitári git – záloha tam nesmie byť", ciel.display()));
    }
    let subor = ciel.join(format!(
        "ORCHIDEA-ZALOHA-KLUCOV-{:04}-{:02}-{:02}_{:02}-{:02}-{:02}.txt",
        cas.0, cas.1, cas.2, cas.3, cas.4, cas.5
    ));
    let priecinok = if kluce.is_dir() { kluce } else { kluce.parent().unwrap_or(kluce) };
    let (ostatne, chyby) = Ostatne::z_priecinka(priecinok);
    let h = nove_heslo(heslo)?;
    let r = (|| {
        let t = zasifruj_zalohu(&k, &ostatne, &h, &nahoda()?, &nahoda()?, KROKY)
            .ok_or("zálohu sa nepodarilo zašifrovať")?;
        novy_subor(&subor, t.as_bytes())?;
        // hneď skúšobná obnova z toho, čo je na USB
        let z =
            rozober_zalohu(&fs::read_to_string(&subor).map_err(|e| format!("{}: {e}", subor.display()))?)?;
        let (spat, ostatne_spat) = otvor_zalohu(&z, &h)?.ok_or("skúšobné otvorenie zálohy zlyhalo")?;
        let (mut a, mut b) = (text_zalohy(&spat, &ostatne_spat), text_zalohy(&k, &ostatne));
        let zhoda = rovnake(&a, &b);
        zotri(&mut a);
        zotri(&mut b);
        if zhoda { Ok(()) } else { Err("skúšobne otvorená záloha má iné kľúče".to_string()) }
    })();
    vymaz_text(h);
    r?;
    Ok(format!(
        "Záloha je hotová a skúšobne otvorená: {}\nodtlačok kľúčov {} · {}\nHeslo si zapíš na papier a ulož inde ako \
         USB kľúč – bez hesla sa záloha nedá otvoriť. Po pridaní ďalšej krabičky urob zálohu znova.{}",
        subor.display(),
        k.odtlacok(),
        ostatne.popis(),
        chyby.iter().map(|e| format!("\nPOZOR, v zálohe nie je: {e}")).collect::<String>()
    ))
}

/// `--kluce-obnova`: kľúče zo zálohy uloží do priečinka `kluce` (chránené týmto počítačom). Iné kľúče neprepíše; súbor,
/// ktorý tento počítač neotvorí, najprv odloží ([`odloz`]).
pub fn obnov(
    zaloha: &Path,
    kluce: &Path,
    o: &Ochrana,
    heslo: &mut Heslo<'_>,
    cas: crate::sklad::Cas,
) -> Result<String, String> {
    let z = rozober_zalohu(&fs::read_to_string(zaloha).map_err(|e| format!("{}: {e}", zaloha.display()))?)?;
    fs::create_dir_all(kluce).map_err(|e| format!("{}: {e}", kluce.display()))?;
    if v_repozitari(kluce) {
        return Err(format!("{} je v repozitári git – tajné kľúče tam nesmú byť", kluce.display()));
    }
    let mut k = None;
    for _ in 0..3 {
        let h = heslo("Heslo zálohy (pri písaní sa nezobrazuje): ").map_err(|e| format!("heslo: {e}"))?;
        let r = otvor_zalohu(&z, &h);
        vymaz_text(h);
        k = r?;
        if k.is_some() {
            break;
        }
        println!("Zlé heslo (alebo je súbor zálohy zmenený). Skús znova.");
    }
    let (k, ostatne) = k.ok_or("záloha sa neotvorila – nič sa nezmenilo")?;
    // iné verejné kľúče v priečinku = iná záloha; zistí sa skôr, ako sa čokoľvek zmení
    ma_verejne(kluce, &k)?;
    let tajny = kluce.join(SUBOR_TAJNYCH);
    let mut odlozeny = None;
    if tajny.symlink_metadata().is_ok() {
        match nacitaj_subor(&tajny, o) {
            Ok(tam) if tam.odtlacok() == k.odtlacok() => {
                uloz_verejne(kluce, &k)?;
                return Ok(format!(
                    "Tie isté kľúče tu už sú – nič sa nezmenilo (odtlačok {}).{}",
                    k.odtlacok(),
                    vrat_ostatne(kluce, &ostatne, cas)
                ));
            }
            Ok(tam) => {
                return Err(format!(
                    "v {} sú iné kľúče ({}) ako v zálohe ({}) – neprepisujem ich",
                    kluce.display(),
                    tam.odtlacok(),
                    k.odtlacok()
                ));
            }
            Err(Nenacitane::Citanie(e)) => return Err(format!("{}: {e}", tajny.display())),
            Err(Nenacitane::Neotvorene(_) | Nenacitane::Poskodene(_)) => {
                odlozeny = Some(odloz(&tajny, cas)?);
            }
        }
    }
    if let Err(e) = uloz(kluce, &k, o) {
        // odložený súbor sa vráti pod pôvodné meno (keď tam nič nie je) – priečinok ostane, ako bol
        if let Some(m) = odlozeny.filter(|_| tajny.symlink_metadata().is_err()) {
            let _ = fs::rename(kluce.join(m), &tajny);
        }
        return Err(e);
    }
    uloz_verejne(kluce, &k)?;
    let odlozene = odlozeny.map_or(String::new(), |m| {
        format!("\nStarý súbor, ktorý sa na tomto počítači nedal otvoriť, je odložený ako {m} (nezmazal sa).")
    });
    Ok(format!(
        "Kľúče sú obnovené v {} (odtlačok {}), skúšobný podpis sedí.{odlozene}{}",
        kluce.display(),
        k.odtlacok(),
        vrat_ostatne(kluce, &ostatne, cas)
    ))
}

/// Vráti do priečinka kľúčov kľúče krabičiek a súbory relé zo zálohy. Čo tam už je, ostane; kľúč krabičky, ktorý tento
/// počítač neotvorí, sa najprv odloží ([`odloz`]). Vráti riadky pre človeka (prázdne, keď ich záloha nemá).
fn vrat_ostatne(kluce: &Path, z: &Ostatne, cas: crate::sklad::Cas) -> String {
    let krabicky = kluce.join(kluce_pc::PRIECINOK_KRABICIEK);
    let (mut vratene, mut boli, mut vety) = (0, 0, Vec::new());
    for (p, text) in &z.krabicky {
        let k = match KlucKrabicky::z_textu(text) {
            Ok(k) if k.pseudonym() == p => k,
            _ => {
                vety.push(format!("kľúč krabičky {p} v zálohe nie je v poriadku"));
                continue;
            }
        };
        let cesta = kluce_pc::cesta(&krabicky, p);
        if cesta.is_file() && kluce_pc::nacitaj(&krabicky, p).is_err() {
            match odloz(&cesta, cas) {
                Ok(m) => {
                    vety.push(format!("starý kľúč krabičky, ktorý sa nedal otvoriť, je odložený ako {m}"))
                }
                Err(e) => {
                    vety.push(e);
                    continue;
                }
            }
        }
        match kluce_pc::uloz(&krabicky, &k) {
            Ok(kluce_pc::Ulozenie::Novy) => vratene += 1,
            Ok(kluce_pc::Ulozenie::UzBol) => boli += 1,
            Err(e) => vety.push(e),
        }
    }
    for (m, obsah) in &z.subory {
        let cesta = kluce.join(m);
        match fs::read(&cesta) {
            Ok(b) if b == *obsah => boli += 1,
            Ok(_) => vety.push(format!("{m} tu už je a je iný ako v zálohe – ostal bez zmeny")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => match novy_subor(&cesta, obsah) {
                Ok(()) => vratene += 1,
                Err(e) => vety.push(e),
            },
            Err(e) => vety.push(format!("{m}: {e}")),
        }
    }
    if z.krabicky.is_empty() && z.subory.is_empty() {
        return String::new();
    }
    let vety: String = vety.iter().map(|v| format!("\nPOZOR: {v}")).collect();
    format!("\nZo zálohy ({}): vrátené {vratene}, už tu boli {boli}.{vety}", z.popis())
}

/// Predvolený priečinok kľúčov: `KLUCE` vedľa priečinka, v ktorom je program (`…\ZBER_MERANI` → `…\KLUCE`).
fn predvoleny_priecinok() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.parent()?.join("KLUCE"))
}

/// `--kluce-odtlacok`: kľúče v programe `program`, porovnané so súborom verejných kľúčov v priečinku `kluce`. Chyba =
/// kľúče neplatia alebo sú iné ako vlastníkove (taká zostava nesmie na kartu).
fn odtlacok(program: &VerejneKluce<'_>, kluce: Option<&Path>) -> Result<String, String> {
    let popis = kanal::popis_klucov(program);
    if program.nastavene() {
        dvojpodpis::skontroluj_kluce(program).map_err(|_| popis.clone())?;
    }
    let Some(t) = kluce.and_then(|d| fs::read_to_string(d.join(SUBOR_VEREJNYCH)).ok()) else {
        return Ok(popis);
    };
    let moje = VerejneKluce {
        p384: pole(&t, "p384").unwrap_or_default(),
        slhdsa: pole(&t, "slhdsa").unwrap_or_default(),
    };
    let o = dvojpodpis::odtlacok_klucov(&moje);
    match program {
        p if *p == moje => Ok(format!("{popis}\n{SUBOR_VEREJNYCH}: odtlačok {o} – SEDÍ")),
        p if !p.nastavene() => Ok(format!("{popis}\n{SUBOR_VEREJNYCH}: odtlačok {o}")),
        _ => Err(format!(
            "{popis}\n{SUBOR_VEREJNYCH}: odtlačok {o} – NESEDÍ, v programe sú iné kľúče; kartu nezapisuj a napíš vláknu A"
        )),
    }
}

/// Príkazy `--kanal-kluce`, `--kluce-zaloha`, `--kluce-obnova`, `--kluce-odtlacok`.
pub fn prikaz(prikaz: &str, arg: &[String], cas: crate::sklad::Cas) -> Result<(), String> {
    let von = match (prikaz, arg) {
        ("--kanal-kluce", [d]) => vytvor(Path::new(d), &SYSTEM)?,
        ("--kluce-zaloha", [ciel, zvysok @ ..]) if zvysok.len() < 2 => {
            let kluce = zvysok.first().map(PathBuf::from).or_else(predvoleny_priecinok);
            let kluce = kluce.ok_or("priečinok KLUCE sa nenašiel – zadaj ho ako druhý údaj")?;
            zalohuj(Path::new(ciel), &kluce, &SYSTEM, &mut heslo_z_konzoly, cas)?
        }
        ("--kluce-obnova", [zaloha, d]) => {
            obnov(Path::new(zaloha), Path::new(d), &SYSTEM, &mut heslo_z_konzoly, cas)?
        }
        ("--kluce-odtlacok", d) if d.len() < 2 => {
            let kluce = d.first().map(PathBuf::from).or_else(predvoleny_priecinok);
            odtlacok(kanal::VEREJNY_KLUC, kluce.as_deref())?
        }
        _ => {
            return Err("použitie: orchidea-zberac --kanal-kluce <priečinok KLUCE> | --kluce-zaloha <priečinok na USB> \
                        [priečinok KLUCE] | --kluce-obnova <súbor zálohy> <priečinok KLUCE> | --kluce-odtlacok \
                        [priečinok KLUCE]"
                .into());
        }
    };
    println!("{von}");
    Ok(())
}

#[cfg(test)]
pub mod skusky {
    use super::*;

    /// Náhradná ochrana len pre skúšky (bajty xor 0x5a za značkou) – nič nechráni, v programe nie je.
    pub const SKUSKA: Ochrana = Ochrana {
        chran: |b| Ok([b"SKUSKA".to_vec(), b.iter().map(|x| x ^ 0x5a).collect()].concat()),
        otvor: |b| {
            let b = b.strip_prefix(b"SKUSKA").ok_or_else(|| io::Error::other("cudzí počítač"))?;
            Ok(b.iter().map(|x| x ^ 0x5a).collect())
        },
    };

    const HESLO: &str = "Dlhé heslo s ľščťž 42";
    const CAS: crate::sklad::Cas = (2027, 1, 1, 10, 20, 30);

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h500-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// Odpovede na výzvy v poradí; po poslednej chyba.
    fn hesla(odpovede: &[&str]) -> impl FnMut(&str) -> io::Result<String> {
        let mut v: Vec<String> = odpovede.iter().rev().map(|s| s.to_string()).collect();
        move |_| v.pop().ok_or_else(|| io::Error::other("koniec vstupu"))
    }

    /// Celá cesta: vytvoriť → znova (nič sa nezmení) → zálohovať → „nový počítač“ → obnoviť → tie isté kľúče.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok ani náhodu systému")]
    fn h500_kluce_zaloha_obnova() {
        let d = docasny("kluce");
        let (kluce, usb, novy) = (d.join("KLUCE"), d.join("USB"), d.join("NOVY-KLUCE"));
        let t = vytvor(&kluce, &SKUSKA).unwrap();
        assert!(t.starts_with("Kľúče sú vytvorené"), "{t}");
        let k = nacitaj(&kluce, &SKUSKA).unwrap();
        let (p384, slhdsa) = k.verejne();
        // verejný súbor má len verejné kľúče; výpis ani súbory nemajú tajné bajty otvorene
        let verejne = fs::read_to_string(kluce.join(SUBOR_VEREJNYCH)).unwrap();
        assert!(
            verejne.contains(&format!("p384={p384}\n")) && verejne.contains(&format!("slhdsa={slhdsa}\n"))
        );
        let tajne = fs::read_to_string(kluce.join(SUBOR_TAJNYCH)).unwrap();
        let b = k.do_bajtov();
        for cast in [&b[..16], &b[16..48], &b[48..64], &b[64..80]] {
            for text in [&t, &verejne, &tajne] {
                assert!(!text.contains(&hex(cast)), "tajné bajty v otvorenom texte");
            }
        }
        // druhý raz nič nezmení; chýbajúci verejný súbor doplní
        fs::remove_file(kluce.join(SUBOR_VEREJNYCH)).unwrap();
        assert!(vytvor(&kluce, &SKUSKA).unwrap().starts_with("Kľúče už existujú"));
        assert_eq!(fs::read_to_string(kluce.join(SUBOR_VEREJNYCH)).unwrap(), verejne);
        assert_eq!(fs::read_to_string(kluce.join(SUBOR_TAJNYCH)).unwrap(), tajne);
        // záloha: krátke heslo, nerovnaké heslá, potom dobré
        let mut h = hesla(&["kratke", HESLO, "iné dlhé heslo 1234", HESLO, HESLO]);
        let t = zalohuj_do(&usb, &kluce, &SKUSKA, &mut h, CAS).unwrap();
        let subor = usb.join("ORCHIDEA-ZALOHA-KLUCOV-2027-01-01_10-20-30.txt");
        assert!(t.contains("skúšobne otvorená") && subor.is_file() && !t.contains(HESLO));
        let zaloha = fs::read_to_string(&subor).unwrap();
        assert!(
            !zaloha.contains(HESLO)
                && !zaloha.contains(&hex(&b[..16]))
                && zaloha.contains("kroky=1000000\n")
                && zaloha.contains("KLUCE-OBNOVA.bat")
                && zaloha.contains("# start /wait \"\" orchidea-zberac.exe")
        );
        // existujúca záloha sa neprepíše
        assert!(zalohuj_do(&usb, &kluce, &SKUSKA, &mut hesla(&[HESLO, HESLO]), CAS).is_err());
        assert_eq!(fs::read_to_string(&subor).unwrap(), zaloha);
        // obnova na „novom počítači“: raz zlé heslo, potom dobré
        let t = obnov(&subor, &novy, &SKUSKA, &mut hesla(&["zle heslo 123456", HESLO]), CAS).unwrap();
        assert!(t.contains("obnovené"), "{t}");
        assert_eq!(nacitaj(&novy, &SKUSKA).unwrap().do_bajtov(), b);
        assert_eq!(fs::read_to_string(novy.join(SUBOR_VEREJNYCH)).unwrap(), verejne);
        assert!(obnov(&subor, &novy, &SKUSKA, &mut hesla(&[HESLO]), CAS).unwrap().contains("už sú"));
        // priečinok s inými kľúčmi sa neprepíše
        let ine = d.join("INE");
        vytvor(&ine, &SKUSKA).unwrap();
        let pred = fs::read(ine.join(SUBOR_TAJNYCH)).unwrap();
        assert!(
            obnov(&subor, &ine, &SKUSKA, &mut hesla(&[HESLO]), CAS).unwrap_err().contains("neprepisujem")
        );
        assert_eq!(fs::read(ine.join(SUBOR_TAJNYCH)).unwrap(), pred);
        // trikrát zlé heslo – nič nevznikne
        let prazdny = d.join("PRAZDNY");
        assert!(obnov(&subor, &prazdny, &SKUSKA, &mut hesla(&["a", "b", "c", HESLO]), CAS).is_err());
        assert!(!prazdny.join(SUBOR_TAJNYCH).exists());
        // verejný súbor bez tajných kľúčov: nové kľúče nevzniknú
        fs::create_dir_all(d.join("LEN-VEREJNE")).unwrap();
        fs::write(d.join("LEN-VEREJNE").join(SUBOR_VEREJNYCH), &verejne).unwrap();
        assert!(vytvor(&d.join("LEN-VEREJNE"), &SKUSKA).unwrap_err().contains("zálohy"));
        // repozitár git
        fs::create_dir_all(d.join("repo/.git")).unwrap();
        assert!(vytvor(&d.join("repo/KLUCE"), &SKUSKA).unwrap_err().contains("repozitári"));
        let _ = fs::remove_dir_all(&d);
    }

    /// **S2, D4:** obnova na počítači, ktorý starý súbor neotvorí (alebo je nedopísaný) – odloží ho pod iným menom,
    /// nezmaže a pokračuje; cudzie verejné kľúče ani zlé heslo nič nezmenia. Vytváranie povie, čo urobiť.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok ani náhodu systému")]
    fn h503_obnova_cez_neotvoritelny_subor() {
        let d = docasny("neotvoritelny");
        let kluce = d.join("KLUCE");
        fs::create_dir_all(&kluce).unwrap();
        let k = TajneKluce::z_nahody(&[7; NAHODA_KLUCOV_B]);
        let subor = d.join("zaloha.txt");
        let zaloha = zasifruj_zalohu(&k, &Ostatne::default(), HESLO, &[1; 32], &[2; 12], KROKY_OD);
        fs::write(&subor, zaloha.unwrap()).unwrap();
        let tajny = kluce.join(SUBOR_TAJNYCH);
        let cudzi = "# x\nodtlacok=1111-2222-3333-4444\ndpapi=00ff\n";
        // zlé heslo a iné verejné kľúče v priečinku – nič sa nezmení
        fs::write(&tajny, cudzi).unwrap();
        assert!(obnov(&subor, &kluce, &SKUSKA, &mut hesla(&["a", "b", "c"]), CAS).is_err());
        fs::write(kluce.join(SUBOR_VEREJNYCH), "p384=04\nslhdsa=00\n").unwrap();
        let e = obnov(&subor, &kluce, &SKUSKA, &mut hesla(&[HESLO]), CAS).unwrap_err();
        assert!(e.contains("iné kľúče") && fs::read_dir(&kluce).unwrap().count() == 2, "{e}");
        fs::remove_file(kluce.join(SUBOR_VEREJNYCH)).unwrap();
        // súbor z iného počítača a potom (v tej istej sekunde) nedopísaný – obidva ostanú odložené
        let nedopisany = "# x\nodtlacok=1111-2222-3333-4444\ndpa";
        for (i, stary) in [cudzi, nedopisany].iter().enumerate() {
            fs::write(&tajny, stary).unwrap();
            let t = obnov(&subor, &kluce, &SKUSKA, &mut hesla(&[HESLO]), CAS).unwrap();
            let meno = format!(
                "{SUBOR_TAJNYCH}.neotvoritelny-2027-01-01_10-20-30{}",
                if i == 0 { "" } else { "-2" }
            );
            assert!(t.contains("obnovené") && t.contains(&meno), "{t}");
            assert_eq!(fs::read_to_string(kluce.join(&meno)).unwrap(), *stary);
            assert_eq!(nacitaj(&kluce, &SKUSKA).unwrap().odtlacok(), k.odtlacok());
        }
        // ochrana zlyhá – starý súbor je späť pod svojím menom
        fs::write(&tajny, cudzi).unwrap();
        let pokazena = Ochrana { chran: |_| Err(io::Error::other("nejde")), ..SKUSKA };
        assert!(obnov(&subor, &kluce, &pokazena, &mut hesla(&[HESLO]), CAS).is_err());
        assert_eq!(fs::read_to_string(&tajny).unwrap(), cudzi);
        // vytváranie s nedopísaným súborom: bez verejných kľúčov poradí nové, s nimi obnovu; nič nezmení
        fs::write(&tajny, nedopisany).unwrap();
        assert!(vytvor(&kluce, &SKUSKA).unwrap_err().contains("KLUCE-OBNOVA.bat"));
        fs::remove_file(kluce.join(SUBOR_VEREJNYCH)).unwrap();
        let e = vytvor(&kluce, &SKUSKA).unwrap_err();
        assert!(e.contains("premenuj súbor") && e.contains("KLUCE-VYTVORIT.bat znova"), "{e}");
        assert_eq!(fs::read_to_string(&tajny).unwrap(), nedopisany);
        let _ = fs::remove_dir_all(&d);
    }

    /// **S3:** v zálohe sú aj kľúče krabičiek a súbory relé; obnova ich vráti, existujúce neprepíše, neotvoriteľný kľúč
    /// krabičky odloží. Neznáma položka nevadí, záloha bez nich (staršia) sa obnoví – to je `h500_poskodene_subory`
    /// a `h503_obnova_cez_neotvoritelny_subor`.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok ani náhodu systému")]
    fn h503_zaloha_krabiciek_a_rele() {
        let d = docasny("krabicky");
        let (kluce, novy) = (d.join("KLUCE"), d.join("NOVY"));
        let krabicky = kluce.join(kluce_pc::PRIECINOK_KRABICIEK);
        fs::create_dir_all(&kluce).unwrap();
        uloz(&kluce, &TajneKluce::z_nahody(&[8; NAHODA_KLUCOV_B]), &SKUSKA).unwrap();
        let kl =
            |i: u8| KlucKrabicky::novy(&std::array::from_fn(|j| (j as u8).wrapping_mul(29) ^ i)).unwrap();
        let (a, b, c) = (kl(1), kl(2), kl(3));
        for k in [&a, &b, &c] {
            kluce_pc::uloz(&krabicky, k).unwrap();
        }
        // kľúč C sa nedá prečítať – v zálohe nebude a povie sa to
        fs::write(kluce_pc::cesta(&krabicky, c.pseudonym()), "zly").unwrap();
        fs::write(kluce.join(rele::SUBOR_RELE), "adresa=https://rele.example.org\r\n").unwrap();
        fs::write(kluce.join(rele::SUBOR_CITACI), "skusobny citaci").unwrap();
        fs::write(kluce.join("ine.txt"), "x").unwrap();
        let t = zalohuj_do(&d, &kluce, &SKUSKA, &mut hesla(&[HESLO, HESLO]), CAS).unwrap();
        assert!(t.contains("kľúče krabičiek: 2, súbory relé: 2"), "{t}");
        assert!(t.contains("POZOR") && t.contains(c.pseudonym()), "{t}");
        let subor = d.join("ORCHIDEA-ZALOHA-KLUCOV-2027-01-01_10-20-30.txt");
        assert!(!fs::read_to_string(&subor).unwrap().contains(a.pseudonym()), "pseudonymy sú zašifrované");
        // nový počítač: neotvoriteľný kľúč A, iné nastavenie relé
        let nove = novy.join(kluce_pc::PRIECINOK_KRABICIEK);
        fs::create_dir_all(&nove).unwrap();
        fs::write(kluce_pc::cesta(&nove, a.pseudonym()), "cudzi pocitac").unwrap();
        fs::write(novy.join(rele::SUBOR_RELE), "adresa=https://ine.example.org\n").unwrap();
        let t = obnov(&subor, &novy, &SKUSKA, &mut hesla(&[HESLO]), CAS).unwrap();
        assert!(t.contains("obnovené") && t.contains("vrátené 3, už tu boli 0"), "{t}");
        assert!(
            t.contains(&format!("{}.kluc.neotvoritelny-", a.pseudonym())) && t.contains("rele.txt tu už je")
        );
        for k in [&a, &b] {
            assert!(kluce_pc::nacitaj(&nove, k.pseudonym()).unwrap().unwrap().rovnaky(k));
        }
        assert_eq!(rele::pseudonymy(&nove).len(), 2, "odložený súbor nie je kľúč krabičky");
        assert_eq!(fs::read_dir(&nove).unwrap().count(), 3);
        assert!(fs::read_to_string(novy.join(rele::SUBOR_RELE)).unwrap().contains("ine.example.org"));
        assert_eq!(fs::read_to_string(novy.join(rele::SUBOR_CITACI)).unwrap(), "skusobny citaci");
        assert!(!novy.join("ine.txt").exists());
        // druhý raz nič nové; chýbajúci kľúč krabičky sa doplní aj vtedy, keď kľúče kanála už sú
        fs::remove_file(kluce_pc::cesta(&nove, b.pseudonym())).unwrap();
        let t = obnov(&subor, &novy, &SKUSKA, &mut hesla(&[HESLO]), CAS).unwrap();
        assert!(t.contains("už sú") && t.contains("vrátené 1, už tu boli 2"), "{t}");
        // text zálohy: neznáme položky sa preskočia, kľúč pod cudzím pseudonymom sa neuloží
        let h = hex(&a.do_textu());
        let o = Ostatne::z_textu(&format!(
            "ina=zz\nkrabicka-{}={h}\nkrabicka-../x={h}\nsubor-../x=00\nkrabicka-{}=zz\n",
            b.pseudonym(),
            c.pseudonym()
        ));
        assert!(o.krabicky.len() == 1 && o.subory.is_empty());
        assert!(
            vrat_ostatne(&d.join("CUDZI"), &o, CAS).contains("nie je v poriadku")
                && !d.join("CUDZI").exists()
        );
        let _ = fs::remove_dir_all(&d);
    }

    /// **S6:** odtlačok kľúčov v programe proti `VEREJNE-KLUCE.TXT` – sedí, nesedí, súbor nie je, kľúč neplatí.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h503_odtlacok_klucov() {
        let d = docasny("odtlacok");
        fs::create_dir_all(&d).unwrap();
        let (a, b) =
            (TajneKluce::z_nahody(&[3; NAHODA_KLUCOV_B]), TajneKluce::z_nahody(&[4; NAHODA_KLUCOV_B]));
        let (pa, sa) = a.verejne();
        let (pb, sb) = b.verejne();
        let (a_v, b_v) = (VerejneKluce { p384: &pa, slhdsa: &sa }, VerejneKluce { p384: &pb, slhdsa: &sb });
        assert!(odtlacok(&a_v, None).unwrap().ends_with(&a.odtlacok()));
        assert!(odtlacok(&a_v, Some(&d)).unwrap().ends_with(&a.odtlacok()), "súbor nie je");
        uloz_verejne(&d, &a).unwrap();
        let t = odtlacok(&a_v, Some(&d)).unwrap();
        assert!(t.ends_with("SEDÍ") && t.matches(&a.odtlacok()).count() == 2, "{t}");
        let e = odtlacok(&b_v, Some(&d)).unwrap_err();
        assert!(e.contains("NESEDÍ") && e.contains(&a.odtlacok()) && e.contains(&b.odtlacok()), "{e}");
        let bez = VerejneKluce { p384: "", slhdsa: "" };
        assert!(odtlacok(&bez, Some(&d)).unwrap().contains(&a.odtlacok()));
        let velke = pa.to_uppercase();
        assert!(odtlacok(&VerejneKluce { p384: &velke, ..a_v }, None).unwrap_err().contains("NEPLATIA"));
        // príkaz s kľúčmi, ktoré sú v programe naozaj
        prikaz("--kluce-odtlacok", &[d.join("nie").display().to_string()], CAS).unwrap();
        let _ = fs::remove_dir_all(&d);
    }

    /// Záloha na ten istý disk: vo Windows sa odmietne skôr, ako sa pýta heslo, a nič nevznikne; inde sa disky
    /// nerozlišujú (tu skončí až na hesle).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h503_zaloha_na_ten_isty_disk() {
        let d = docasny("disk");
        let (kluce, ciel) = (d.join("KLUCE"), d.join("USB"));
        fs::create_dir_all(&kluce).unwrap();
        uloz(&kluce, &TajneKluce::z_nahody(&[6; NAHODA_KLUCOV_B]), &SKUSKA).unwrap();
        let mut pytane = 0;
        let e = zalohuj(
            &ciel,
            &kluce,
            &SKUSKA,
            &mut |_: &str| {
                pytane += 1;
                Err(io::Error::other("koniec vstupu"))
            },
            CAS,
        )
        .unwrap_err();
        assert_eq!(
            (e.contains("na tom istom disku"), pytane),
            (cfg!(windows), usize::from(!cfg!(windows))),
            "{e}"
        );
        assert_eq!(fs::read_dir(&ciel).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&d);
    }

    /// Poškodené a cudzie súbory: iný počítač, zmenený riadok, slabšie kroky, orezaná záloha.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h500_poskodene_subory() {
        let k = TajneKluce::z_nahody(&[5; NAHODA_KLUCOV_B]);
        let t = zasifruj_zalohu(&k, &Ostatne::default(), HESLO, &[1; 32], &[2; 12], KROKY_OD).unwrap();
        let otvor = |t: &str| rozober_zalohu(t).and_then(|z| otvor_zalohu(&z, HESLO));
        let (spat, ostatne) = otvor(&t).unwrap().unwrap();
        assert_eq!(spat.do_bajtov(), k.do_bajtov());
        assert!(ostatne.krabicky.is_empty() && ostatne.subory.is_empty());
        assert!(otvor(&t.replace('\n', "\r\n")).unwrap().is_some(), "konce riadkov z editora");
        // zmenená hlavička (soľ, kroky v medziach, odtlačok) alebo šifra → neotvorí sa
        let iny_odtlacok = t.replace(&k.odtlacok(), "0000-0000-0000-0000");
        for zly in [
            t.replace("sol=01", "sol=02"),
            t.replace("nonce=02", "nonce=03"),
            t.replace("kroky=600000", "kroky=600001"),
            iny_odtlacok,
            t.replacen("data=", "data=00", 1),
        ] {
            assert_ne!(zly, t);
            assert!(otvor(&zly).unwrap().is_none());
        }
        for zly in [
            t.replace("kroky=600000", "kroky=1000"),
            t.replace("kroky=600000", "kroky=4000000000"),
            t.replace("format=", "format=x"),
            t.replace("kdf=pbkdf2-hmac-sha256", "kdf=ziadna"),
            t.replace("sol=", "soll="),
            t.trim_end().to_string() + "zz\n",
            t.clone() + "data=00\n",
            t[..t.find("data=").unwrap()].to_string(),
            String::new(),
        ] {
            assert!(otvor(&zly).is_err(), "{zly}");
        }
        let d = docasny("poskodene");
        fs::create_dir_all(&d).unwrap();
        uloz(&d, &k, &SKUSKA).unwrap();
        let c = d.join(SUBOR_TAJNYCH);
        let dobry = fs::read_to_string(&c).unwrap();
        let cudzi = hex(b"SKUSKA");
        for (zly, co) in [
            (dobry.replace(&cudzi, "00"), "iný počítač"),
            (dobry.replace("dpapi=", "dpap="), "nie je to súbor"),
            (dobry[..dobry.find("dpapi=").unwrap() + 6].to_string(), "nedopísaný"),
            (dobry.replace(&k.odtlacok(), "0000-0000-0000-0000"), "odtlačok"),
            (dobry[..dobry.len() - 41].to_string() + "\n", "poškodený"),
        ] {
            fs::write(&c, zly).unwrap();
            let e = nacitaj(&d, &SKUSKA).unwrap_err();
            assert!(e.contains(co), "{co}: {e}");
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// Mimo Windows sa tajné kľúče bez ochrany neuložia a nič nezostane na disku.
    #[test]
    #[cfg(all(not(windows), not(target_family = "wasm")))]
    fn h500_mimo_windows_nic() {
        let d = docasny("mimo");
        assert!(vytvor(&d, &SYSTEM).unwrap_err().contains("Windows"));
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&d);
    }

    /// Windows: skutočné DPAPI tam a späť, zmenený blok sa neotvorí.
    #[test]
    #[cfg(windows)]
    fn h500_dpapi_tam_a_spat() {
        let b = (SYSTEM.chran)(b"skuska").unwrap();
        assert!(!b.windows(6).any(|w| w == b"skuska"));
        assert_eq!((SYSTEM.otvor)(&b).unwrap(), b"skuska");
        let mut zly = b.clone();
        let n = zly.len();
        zly[n - 1] ^= 1;
        assert!((SYSTEM.otvor)(&zly).is_err());
    }
}

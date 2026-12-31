//! **Surové (zašifrované) správy na disku a ochrana pred zahltením (H501).** Kľúč nikto z týchto dvoch strán
//! nepotrebuje – rozhoduje len tvar, pseudonym a počty:
//!
//! - server zberača ukladá správy zo záložnej cesty do `SIFRA_RRRR-MM-DD.txt` (synchronizuje sa na počítač);
//! - zberač na počítači ukladá správy z relé do `RELE_RRRR-MM-DD.txt` (ostáva na počítači) – id oboch ciest sa tak
//!   nemiešajú.
//!
//! **Zahltenie.** Tému záložnej cesty môže poznať aj cudzí človek a pravosť správy vie overiť až počítač. Preto:
//!
//! - krabička **so známym pseudonymom** ([`SUBOR_ZNAMYCH`] z počítača vlastníka) má vlastný strop na každú hodinu – smeti
//!   iného pseudonymu ani zahltenie v inej hodine jej miesto nevezmú;
//! - **všetky neznáme** pseudonymy majú jeden malý spoločný strop na deň;
//! - čo je nad strop, sa neuloží, len spočíta.

use super::{
    EXTERNE, Prijata, SERVER_NAJVIAC_DEN, SUROVE, datum, je_pseudonym, riadok_surovy, tvar_spravy,
    z_riadku_suroveho,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Surové správy z relé (len na počítači, nesynchronizujú sa).
pub const Z_RELE: &str = "RELE_";
/// Pseudonymy krabičiek vlastníka v koreni priečinka meraní: počítač pripisuje, synchronizácia prenesie na server.
pub const SUBOR_ZNAMYCH: &str = "_hlasenia-krabicky.txt";
/// Najviac známych krabičiek (ochrana pred poškodeným súborom).
const ZNAMYCH_NAJVIAC: usize = 500;
/// Neznáme pseudonymy spolu za deň, keď zoznam známych je.
const NEZNAME_DEN: usize = 100;
/// Najviac neznámych pseudonymov (priečinkov) za deň.
const NEZNAMYCH_PSEUDONYMOV_DEN: usize = 20;
/// Všetko spolu za deň (≈ 20 MB) – posledná poistka disku.
const SPOLU_DEN: usize = 5000;

/// Ktorou cestou správa prišla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cesta {
    /// `ntfy.sh` (server zberača)
    Zaloha,
    /// vlastné relé (zberač na počítači)
    Rele,
}

impl Cesta {
    /// Začiatok mena surového súboru.
    pub fn predpona(self) -> &'static str {
        match self {
            Cesta::Zaloha => SUROVE,
            Cesta::Rele => Z_RELE,
        }
    }

    /// Strop známej krabičky na hodinu. Krabička pošle za hodinu najviac súhrn (8), kritickú správu každých 10 min a
    /// hlásenie problému s fotkou (~18). Relé pustí len zapísané krabičky a má vlastný denný strop (najviac 999) – tu
    /// je len poistka nad ním, aby sa žiadna skutočná správa nestratila.
    fn znama_hodina(self) -> usize {
        match self {
            Cesta::Zaloha => 48,
            Cesta::Rele => 1000,
        }
    }
}

/// Výsledok uloženia.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ulozene {
    pub nove: usize,
    pub duplicitne: usize,
    /// nemajú tvar správy hlásení – neuložia sa
    pub smeti: usize,
    /// nad stropom (zahltenie) – neuložia sa
    pub nad_limit: usize,
}

impl std::ops::AddAssign for Ulozene {
    fn add_assign(&mut self, o: Ulozene) {
        self.nove += o.nove;
        self.duplicitne += o.duplicitne;
        self.smeti += o.smeti;
        self.nad_limit += o.nad_limit;
    }
}

/// Čo je v jednom dni už uložené.
#[derive(Default)]
struct Den {
    ids: BTreeSet<String>,
    spolu: usize,
    /// (pseudonym, hodina) → počet
    hodiny: BTreeMap<(String, u64), usize>,
    nezname: usize,
    neznami: BTreeSet<String>,
}

impl Den {
    fn nacitaj(koren: &Path, d: &str, cesta: Cesta, znami: &BTreeSet<String>) -> Den {
        let mut v = Den::default();
        for e in fs::read_dir(koren.join(EXTERNE).join(&d[..7])).into_iter().flatten().flatten() {
            let Ok(p) = e.file_name().into_string() else { continue };
            let Ok(t) = fs::read_to_string(e.path().join(format!("{}{d}.txt", cesta.predpona()))) else {
                continue;
            };
            for r in t.lines().filter_map(z_riadku_suroveho) {
                v.zapocitaj(&r, &p, znami);
            }
        }
        v
    }

    fn zapocitaj(&mut self, r: &Prijata, p: &str, znami: &BTreeSet<String>) {
        self.ids.insert(r.id.clone());
        self.spolu += 1;
        if znami.contains(p) {
            *self.hodiny.entry((p.to_string(), r.cas / 3600)).or_default() += 1;
        } else {
            self.nezname += 1;
            self.neznami.insert(p.to_string());
        }
    }

    fn je_miesto(&self, r: &Prijata, p: &str, cesta: Cesta, znami: &BTreeSet<String>) -> bool {
        if self.spolu >= SPOLU_DEN {
            return false;
        }
        if znami.contains(p) {
            let n = self.hodiny.get(&(p.to_string(), r.cas / 3600)).copied().unwrap_or(0);
            return n < cesta.znama_hodina();
        }
        // bez zoznamu (starší zberač na počítači) platí doterajší spoločný strop dňa
        let strop = if znami.is_empty() { SERVER_NAJVIAC_DEN } else { NEZNAME_DEN };
        self.nezname < strop && (self.neznami.contains(p) || self.neznami.len() < NEZNAMYCH_PSEUDONYMOV_DEN)
    }
}

/// Známe pseudonymy z [`SUBOR_ZNAMYCH`].
pub fn znami(koren: &Path) -> BTreeSet<String> {
    fs::read_to_string(koren.join(SUBOR_ZNAMYCH))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|p| je_pseudonym(p))
        .take(ZNAMYCH_NAJVIAC)
        .map(str::to_string)
        .collect()
}

/// Počítač vlastníka: pripíše do [`SUBOR_ZNAMYCH`] pseudonymy, ktoré v ňom ešte nie sú (len pribúdajú – tak ho prenáša
/// synchronizácia).
pub fn dopln_znamych(koren: &Path, pseudonymy: &BTreeSet<String>) -> io::Result<()> {
    let su = znami(koren);
    let mut t: String = pseudonymy.difference(&su).map(|p| format!("{p}\n")).collect();
    if t.is_empty() {
        return Ok(());
    }
    let cesta = koren.join(SUBOR_ZNAMYCH);
    if !cesta.exists() {
        t.insert_str(0, "# ORCHIDEA – pseudonymy krabičiek pre hlásenia mimo LAN (H501), len pribúdajú\n");
    }
    fs::OpenOptions::new().create(true).append(true).open(cesta)?.write_all(t.as_bytes())
}

/// Uloží prijaté správy **zašifrované** do `_externe/RRRR-MM/<pseudonym>/<cesta>RRRR-MM-DD.txt` (len pripisuje, nič
/// nemaže). Správy bez tvaru hlásení a nad stropom sa len spočítajú; rovnaké id sa neuloží dvakrát.
pub fn uloz(
    koren: &Path,
    prijate: &[Prijata],
    cesta: Cesta,
    znami: &BTreeSet<String>,
) -> io::Result<Ulozene> {
    let mut u = Ulozene::default();
    let mut dni: BTreeMap<String, Den> = BTreeMap::new();
    // (pseudonym, deň) → riadky; každý súbor sa otvorí raz
    let mut nove: BTreeMap<(String, String), String> = BTreeMap::new();
    for p in prijate {
        let Some((pseudonym, _)) = tvar_spravy(&p.sprava) else {
            u.smeti += 1;
            continue;
        };
        let d = datum(p.cas);
        let den = dni.entry(d.clone()).or_insert_with(|| Den::nacitaj(koren, &d, cesta, znami));
        if den.ids.contains(&p.id) {
            u.duplicitne += 1;
        } else if !den.je_miesto(p, pseudonym, cesta, znami) {
            u.nad_limit += 1;
        } else {
            den.zapocitaj(p, pseudonym, znami);
            nove.entry((pseudonym.to_string(), d)).or_default().push_str(&riadok_surovy(p));
            u.nove += 1;
        }
    }
    for ((pseudonym, d), riadky) in nove {
        let priecinok = koren.join(EXTERNE).join(&d[..7]).join(pseudonym);
        fs::create_dir_all(&priecinok)?;
        let c = priecinok.join(format!("{}{d}.txt", cesta.predpona()));
        let mut f = fs::OpenOptions::new().create(true).append(true).open(c)?;
        f.write_all(riadky.as_bytes())?;
        f.sync_all()?;
    }
    Ok(u)
}

#[cfg(test)]
mod skusky {
    use super::super::nesynchronizovat;
    use super::*;

    const CAS: u64 = 1_797_897_600; // 2026-12-22 00:00 UTC

    fn sprava(pseudonym: &str, i: usize) -> String {
        format!("OH2 {pseudonym} {}", orchidea_pomocky::base64::zakoduj_url(&[i as u8; 60]))
    }

    /// **H501 – zahltenie:** tisíce správ so správnym tvarom neznámych aj známeho pseudonymu – disk aj počet priečinkov
    /// majú strop, správy inej známej krabičky a ďalšej hodiny sa uložia všetky; nad strop len počet.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h501_zahltenie() {
        let k = std::env::temp_dir().join(format!("orchidea-h501-zahltenie-{}", std::process::id()));
        let _ = fs::remove_dir_all(&k);
        fs::create_dir_all(&k).unwrap();
        let (a, b) = ("aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb");
        dopln_znamych(&k, &[a.to_string(), b.to_string()].into()).unwrap();
        let pred = fs::read_to_string(k.join(SUBOR_ZNAMYCH)).unwrap();
        dopln_znamych(&k, &[a.to_string()].into()).unwrap();
        assert_eq!(fs::read_to_string(k.join(SUBOR_ZNAMYCH)).unwrap(), pred, "nič nové sa nepripíše");
        let z = znami(&k);
        assert_eq!(z.len(), 2);
        // 3 000 správ náhodných pseudonymov a 3 000 správ pseudonymu A v jednej hodine
        let mut v = Vec::new();
        for i in 0..3000usize {
            let p =
                |t: char, s: String| Prijata { id: format!("{t}{i}"), cas: CAS + i as u64 % 3600, sprava: s };
            v.push(p('n', sprava(&format!("{:016x}", 0x1000 + i), i)));
            v.push(p('a', sprava(a, i)));
        }
        let u = uloz(&k, &v, Cesta::Zaloha, &z).unwrap();
        assert_eq!(
            (u.nove, u.nad_limit),
            (NEZNAMYCH_PSEUDONYMOV_DEN + 48, 6000 - NEZNAMYCH_PSEUDONYMOV_DEN - 48)
        );
        // krabička B v tej istej hodine a A v ďalšej hodine – všetko
        let davka = |t: char, p: &str, cas: u64| -> Vec<Prijata> {
            (0..30).map(|i| Prijata { id: format!("{t}{i}"), cas, sprava: sprava(p, i) }).collect()
        };
        assert_eq!(uloz(&k, &davka('b', b, CAS + 50), Cesta::Zaloha, &z).unwrap().nove, 30);
        assert_eq!(uloz(&k, &davka('c', a, CAS + 3600), Cesta::Zaloha, &z).unwrap().nove, 30);
        // jeden neznámy pseudonym, ktorý už priečinok má, najviac do spoločného stropu
        let jeden: Vec<Prijata> = (0..500)
            .map(|i| Prijata {
                id: format!("j{i}"),
                cas: CAS,
                sprava: sprava(&format!("{:016x}", 0x1000), i),
            })
            .collect();
        assert_eq!(
            uloz(&k, &jeden, Cesta::Zaloha, &z).unwrap().nove,
            NEZNAME_DEN - NEZNAMYCH_PSEUDONYMOV_DEN
        );
        let priecinkov = fs::read_dir(k.join("_externe/2026-12")).unwrap().count();
        assert_eq!(priecinkov, 2 + NEZNAMYCH_PSEUDONYMOV_DEN);
        // relé má vlastné súbory a vlastné id – rovnaké id z oboch ciest sa nemýlia
        let r = uloz(&k, &davka('b', b, CAS + 50), Cesta::Rele, &z).unwrap();
        assert_eq!((r.nove, r.duplicitne), (30, 0));
        assert!(nesynchronizovat(&format!("_externe/2026-12/{b}/RELE_2026-12-22.txt")));
        assert!(!nesynchronizovat(&format!("_externe/2026-12/{b}/SIFRA_2026-12-22.txt")));
        assert!(!nesynchronizovat(SUBOR_ZNAMYCH));
        let _ = fs::remove_dir_all(&k);
    }
}

//! **Surové (zašifrované) správy na disku a ochrana pred zahltením (H501).** Kľúč nikto z týchto dvoch strán
//! nepotrebuje – rozhoduje len tvar, pseudonym a počty:
//!
//! - server zberača ukladá správy zo záložnej cesty do `SIFRA_RRRR-MM-DD.txt` (synchronizuje sa na počítač);
//! - zberač na počítači ukladá správy z relé do `RELE_RRRR-MM-DD.txt` (ostáva na počítači) – id oboch ciest sa tak
//!   nemiešajú.
//!
//! **Zahltenie.** Tému záložnej cesty môže poznať aj cudzí človek a pravosť správy vie overiť až počítač. Preto:
//!
//! - krabička **so známym pseudonymom** ([`SUBOR_ZNAMYCH`] z počítača vlastníka) má vlastný strop na hodinu aj na deň –
//!   správy s iným pseudonymom jej miesto nevezmú (H503: nijaký strop nie je spoločný pre viac krabičiek);
//! - čo je v záložnej ceste nad jej strop, server **odloží** do `ODLOZENE_RRRR-MM-DD.txt` (H503); počítač v ňom pravé
//!   správy spozná podľa značky. Aj tento súbor má strop, rozdelený medzi známe krabičky;
//! - **všetky neznáme** pseudonymy majú jeden malý spoločný strop na deň;
//! - čo sa nezmestí ani tam, sa neuloží, len spočíta.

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
/// Správy známej krabičky nad jej stropom (H503) – prenášajú sa na počítač ako [`SUROVE`].
pub const ODLOZENE: &str = "ODLOZENE_";
/// Pseudonymy krabičiek vlastníka v koreni priečinka meraní: počítač pripisuje, synchronizácia prenesie na server.
pub const SUBOR_ZNAMYCH: &str = "_hlasenia-krabicky.txt";
/// Najviac známych krabičiek (ochrana pred poškodeným súborom).
const ZNAMYCH_NAJVIAC: usize = 500;
/// Neznáme pseudonymy spolu za deň, keď zoznam známych je.
const NEZNAME_DEN: usize = 100;
/// Najviac neznámych pseudonymov (priečinkov) za deň.
const NEZNAMYCH_PSEUDONYMOV_DEN: usize = 20;
/// Známe krabičky spolu za deň (≈ 20 MB), rozdelené medzi ne rovným dielom.
const ZNAME_DEN: usize = 5000;
/// Najmenší diel jednej krabičky (bežný deň je pod 100 správ).
const ZNAMA_DEN_NAJMENEJ: usize = 240;
/// Odložené správy spolu za deň, rozdelené medzi známe krabičky rovným dielom.
const ODLOZENE_DEN_B: usize = 20 << 20;

/// Ktorou cestou správa prišla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cesta {
    /// `ntfy.sh` (server zberača)
    Zaloha,
    /// vlastné relé (zberač na počítači)
    Rele,
    /// `ntfy.sh`, nad stropom krabičky (H503)
    Odlozene,
}

impl Cesta {
    /// Začiatok mena surového súboru.
    pub fn predpona(self) -> &'static str {
        match self {
            Cesta::Zaloha => SUROVE,
            Cesta::Rele => Z_RELE,
            Cesta::Odlozene => ODLOZENE,
        }
    }

    /// Strop známej krabičky na hodinu. Krabička pošle za hodinu najviac súhrn (8), kritickú správu každých 10 min a
    /// hlásenie problému s fotkou (~18). Relé pustí len zapísané krabičky a má vlastný denný strop (najviac 999) – tu
    /// je len poistka nad ním, aby sa žiadna skutočná správa nestratila.
    fn znama_hodina(self) -> usize {
        match self {
            Cesta::Zaloha | Cesta::Odlozene => 48,
            Cesta::Rele => 1000,
        }
    }

    /// Strop známej krabičky na deň, keď ich je `znamych` (relé má vlastný denný strop, tu len poistka).
    fn znama_den(self, znamych: usize) -> usize {
        match self {
            Cesta::Zaloha | Cesta::Odlozene => (ZNAME_DEN / znamych.max(1)).max(ZNAMA_DEN_NAJMENEJ),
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
    /// nad stropom známej krabičky – uložené do [`ODLOZENE`], posúdi ich počítač
    pub odlozene: usize,
}

impl std::ops::AddAssign for Ulozene {
    fn add_assign(&mut self, o: Ulozene) {
        self.nove += o.nove;
        self.duplicitne += o.duplicitne;
        self.smeti += o.smeti;
        self.nad_limit += o.nad_limit;
        self.odlozene += o.odlozene;
    }
}

/// Čo je v jednom dni už uložené.
#[derive(Default)]
struct Den {
    ids: BTreeSet<String>,
    /// (pseudonym, hodina) → počet
    hodiny: BTreeMap<(String, u64), usize>,
    /// známy pseudonym → počet za deň
    zname: BTreeMap<String, usize>,
    /// známy pseudonym → bajty odložených správ
    odlozene_b: BTreeMap<String, usize>,
    nezname: usize,
    neznami: BTreeSet<String>,
}

impl Den {
    fn nacitaj(koren: &Path, d: &str, cesta: Cesta, znami: &BTreeSet<String>) -> Den {
        let mut v = Den::default();
        for e in fs::read_dir(koren.join(EXTERNE).join(&d[..7])).into_iter().flatten().flatten() {
            let Ok(p) = e.file_name().into_string() else { continue };
            let citaj = |c: Cesta| fs::read_to_string(e.path().join(format!("{}{d}.txt", c.predpona()))).ok();
            for r in citaj(cesta).unwrap_or_default().lines().filter_map(z_riadku_suroveho) {
                v.zapocitaj(&r, &p, znami);
            }
            if cesta == Cesta::Zaloha
                && let Some(t) = citaj(Cesta::Odlozene)
            {
                v.ids.extend(t.lines().filter_map(z_riadku_suroveho).map(|r| r.id));
                v.odlozene_b.insert(p, t.len());
            }
        }
        v
    }

    fn zapocitaj(&mut self, r: &Prijata, p: &str, znami: &BTreeSet<String>) {
        self.ids.insert(r.id.clone());
        if znami.contains(p) {
            *self.zname.entry(p.to_string()).or_default() += 1;
            *self.hodiny.entry((p.to_string(), r.cas / 3600)).or_default() += 1;
        } else {
            self.nezname += 1;
            self.neznami.insert(p.to_string());
        }
    }

    fn je_miesto(&self, r: &Prijata, p: &str, cesta: Cesta, znami: &BTreeSet<String>) -> bool {
        if znami.contains(p) {
            let hodina = self.hodiny.get(&(p.to_string(), r.cas / 3600)).copied().unwrap_or(0);
            let den = self.zname.get(p).copied().unwrap_or(0);
            return hodina < cesta.znama_hodina() && den < cesta.znama_den(znami.len());
        }
        // bez zoznamu (starší zberač na počítači) platí doterajší spoločný strop dňa
        let strop = if znami.is_empty() { SERVER_NAJVIAC_DEN } else { NEZNAME_DEN };
        self.nezname < strop && (self.neznami.contains(p) || self.neznami.len() < NEZNAMYCH_PSEUDONYMOV_DEN)
    }
}

impl Den {
    /// Odloží riadok známej krabičky, ktorý je nad jej stropom; `false` = ani tam už nie je miesto.
    fn odloz(&mut self, r: &Prijata, p: &str, riadok_b: usize, znami: &BTreeSet<String>) -> bool {
        if !znami.contains(p) {
            return false;
        }
        let b = self.odlozene_b.entry(p.to_string()).or_default();
        if *b + riadok_b > ODLOZENE_DEN_B / znami.len() {
            return false;
        }
        *b += riadok_b;
        self.ids.insert(r.id.clone());
        true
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
/// nemaže). Správy známej krabičky zo záložnej cesty nad jej stropom idú do [`ODLOZENE`]; ostatné nad stropom a správy
/// bez tvaru hlásení sa len spočítajú; rovnaké id sa neuloží dvakrát.
pub fn uloz(
    koren: &Path,
    prijate: &[Prijata],
    cesta: Cesta,
    znami: &BTreeSet<String>,
) -> io::Result<Ulozene> {
    let mut u = Ulozene::default();
    let mut dni: BTreeMap<String, Den> = BTreeMap::new();
    // (pseudonym, deň, cesta) → riadky; každý súbor sa otvorí raz
    let mut nove: BTreeMap<(String, String, Cesta), String> = BTreeMap::new();
    for p in prijate {
        let Some((pseudonym, _)) = tvar_spravy(&p.sprava) else {
            u.smeti += 1;
            continue;
        };
        let d = datum(p.cas);
        let den = dni.entry(d.clone()).or_insert_with(|| Den::nacitaj(koren, &d, cesta, znami));
        if den.ids.contains(&p.id) {
            u.duplicitne += 1;
            continue;
        }
        let riadok = riadok_surovy(p);
        let kam = if den.je_miesto(p, pseudonym, cesta, znami) {
            den.zapocitaj(p, pseudonym, znami);
            u.nove += 1;
            cesta
        } else if cesta == Cesta::Zaloha && den.odloz(p, pseudonym, riadok.len(), znami) {
            u.odlozene += 1;
            Cesta::Odlozene
        } else {
            u.nad_limit += 1;
            continue;
        };
        nove.entry((pseudonym.to_string(), d, kam)).or_default().push_str(&riadok);
    }
    for ((pseudonym, d, cesta), riadky) in nove {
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
    /// majú strop, správy inej známej krabičky a ďalšej hodiny sa uložia všetky; známa nad stropom sa odloží, neznáme
    /// sa len spočítajú.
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
            (u.nove, u.nad_limit, u.odlozene),
            (NEZNAMYCH_PSEUDONYMOV_DEN + 48, 3000 - NEZNAMYCH_PSEUDONYMOV_DEN, 3000 - 48)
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
        assert!(!nesynchronizovat(&format!("_externe/2026-12/{b}/ODLOZENE_2026-12-22.txt")));
        assert!(!nesynchronizovat(SUBOR_ZNAMYCH));
        let _ = fs::remove_dir_all(&k);
    }

    /// **H503 (S1):** aj keď desať známych pseudonymov minie všetky svoje stropy na celý deň, ďalšia krabička má svoje
    /// miesto; odložené majú strop na krabičku a opakovaná dávka sa neodloží dvakrát.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h503_stropy_nie_su_spolocne() {
        let k = std::env::temp_dir().join(format!("orchidea-h503-stropy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&k);
        fs::create_dir_all(&k).unwrap();
        // 500 známych: diel odložených je 41 943 B a denný diel 240 správ
        let pseudonym = |i: usize| format!("{:016x}", 0xabc0_0000 + i);
        let z: BTreeSet<String> = (0..ZNAMYCH_NAJVIAC).map(pseudonym).collect();
        let v: Vec<Prijata> = (0..10 * 24 * 60)
            .map(|i| Prijata {
                id: format!("z{i}"),
                cas: CAS + (i / 600) as u64 * 3600,
                sprava: sprava(&pseudonym(i % 10), i),
            })
            .collect();
        let u = uloz(&k, &v, Cesta::Zaloha, &z).unwrap();
        assert_eq!(u.nove, 10 * ZNAMA_DEN_NAJMENEJ);
        assert_eq!(u.nove + u.odlozene + u.nad_limit, v.len());
        let odlozeny = k.join(format!("_externe/2026-12/{}/ODLOZENE_2026-12-22.txt", pseudonym(3)));
        let velkost = fs::metadata(&odlozeny).unwrap().len() as usize;
        assert!((40_000..=ODLOZENE_DEN_B / ZNAMYCH_NAJVIAC).contains(&velkost), "{velkost}");
        // tá istá dávka znova (stav po páde servera) – nič sa nepridá
        let znova = uloz(&k, &v, Cesta::Zaloha, &z).unwrap();
        assert_eq!((znova.nove, znova.odlozene, znova.duplicitne), (0, 0, u.nove + u.odlozene));
        assert_eq!(fs::metadata(&odlozeny).unwrap().len() as usize, velkost);
        // jedenásta krabička v poslednej hodine
        let dalsia: Vec<Prijata> = (0..40)
            .map(|i| Prijata { id: format!("d{i}"), cas: CAS + 23 * 3600, sprava: sprava(&pseudonym(11), i) })
            .collect();
        assert_eq!(uloz(&k, &dalsia, Cesta::Zaloha, &z).unwrap().nove, 40);
        // cez relé sa neodkladá a denný diel záložnej cesty tam neplatí
        let rele: Vec<Prijata> = (0..999)
            .map(|i| Prijata { id: format!("r{i}"), cas: CAS, sprava: sprava(&pseudonym(3), i) })
            .collect();
        assert_eq!(uloz(&k, &rele, Cesta::Rele, &z).unwrap(), Ulozene { nove: 999, ..Ulozene::default() });
        let _ = fs::remove_dir_all(&k);
    }
}

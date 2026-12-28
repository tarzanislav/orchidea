//! **Vyrovnávacia pamäť zoznamov** na disku (`%APPDATA%\ORCHIDEA\STAHOVAC\pamat\`) – šetrnosť k serveru: zoznam
//! sa zo servera berie najviac raz za [`PLATNOST_S`] (12 h) alebo na príkaz vlastníka.
//!
//! **Nikdy sa neukladá surová odpoveď servera** (odpoveď účtu nesie meno a heslo, položky môžu mať adresy
//! s prihlásením) – len vybrané polia v **vlastnom textovom tvare**: prvý riadok
//! `ORCHIDEA-STAHOVAC-PAMAT 1 <odtlačok účtu> <čas uloženia>`, potom riadky s poľami oddelenými tabulátorom
//! (únik `\\`, `\t`, `\n`, `\r`). Odtlačok účtu (FNV-1a zo servera a mena, bez hesla) zabráni použiť zoznam
//! iného účtu. Zápis cez dočasný súbor a premenovanie.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Platnosť zoznamu v sekundách (12 h).
pub const PLATNOST_S: i64 = 12 * 3600;
const VERZIA: &str = "ORCHIDEA-STAHOVAC-PAMAT 1";

/// Riadok záznamu – polia ako text.
pub type Riadok = Vec<String>;

/// Vyrovnávacia pamäť jedného účtu.
#[derive(Debug, Clone)]
pub struct Pamat {
    pub priecinok: PathBuf,
    pub ucet: u64,
    pub platnost_s: i64,
    /// zoznam uložený skôr sa neberie (príkaz „Obnoviť zoznamy“)
    pub najskor: i64,
}

/// Únik poľa (tabulátor, koniec riadka, spätná lomka).
pub fn unik(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '\\' => v.push_str("\\\\"),
            '\t' => v.push_str("\\t"),
            '\n' => v.push_str("\\n"),
            '\r' => v.push_str("\\r"),
            c => v.push(c),
        }
    }
    v
}

/// Opak [`unik`].
pub fn bez_uniku(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    let mut z = t.chars();
    while let Some(c) = z.next() {
        if c != '\\' {
            v.push(c);
            continue;
        }
        match z.next() {
            Some('t') => v.push('\t'),
            Some('n') => v.push('\n'),
            Some('r') => v.push('\r'),
            Some(c) => v.push(c),
            None => {}
        }
    }
    v
}

/// Riadok do súboru.
pub fn riadok_textom(r: &[String]) -> String {
    r.iter().map(|p| unik(p)).collect::<Vec<_>>().join("\t")
}

/// Riadok zo súboru.
pub fn riadok_z_textu(t: &str) -> Riadok {
    t.split('\t').map(bez_uniku).collect()
}

/// Vymení súbor naraz: nový text pod menom s príponou `.nove`, potom premenovanie. Kto súbor práve číta, dostane
/// celý starý alebo celý nový. Obsah je na disku skôr než nové meno, inak by po výpadku prúdu ostal prázdny súbor.
pub fn vymen(c: &Path, t: &str) -> io::Result<()> {
    let mut nove = c.as_os_str().to_owned();
    nove.push(".nove");
    let mut f = fs::File::create(&nove)?;
    f.write_all(t.as_bytes())?;
    f.sync_data()?;
    drop(f);
    fs::rename(&nove, c)
}

/// Meno súboru: len písmená, číslice, `-` a `_` (identifikátory kategórií prichádzajú zo servera).
pub fn meno_suboru(meno: &str) -> String {
    let m: String = meno
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(80)
        .collect();
    format!("{m}.txt")
}

impl Pamat {
    pub fn nova(priecinok: &Path, ucet: u64) -> Pamat {
        Pamat { priecinok: priecinok.to_path_buf(), ucet, platnost_s: PLATNOST_S, najskor: 0 }
    }

    fn cesta(&self, meno: &str) -> PathBuf {
        self.priecinok.join(meno_suboru(meno))
    }

    /// Platný zoznam (ten istý účet, nie starší ako platnosť); inak `None`.
    pub fn nacitaj(&self, meno: &str, teraz: i64) -> Option<Vec<Riadok>> {
        let t = fs::read_to_string(self.cesta(meno)).ok()?;
        let mut riadky = t.lines();
        let hlavicka = riadky.next()?;
        let zvysok = hlavicka.strip_prefix(VERZIA)?.trim();
        let (ucet, cas) = zvysok.split_once(' ')?;
        let ucet = u64::from_str_radix(ucet, 16).ok()?;
        let cas: i64 = cas.trim().parse().ok()?;
        if ucet != self.ucet || teraz - cas > self.platnost_s || cas > teraz + 300 || cas < self.najskor {
            return None;
        }
        Some(riadky.map(riadok_z_textu).collect())
    }

    /// Uloží zoznam.
    pub fn uloz(&self, meno: &str, teraz: i64, riadky: &[Riadok]) -> io::Result<()> {
        fs::create_dir_all(&self.priecinok)?;
        let mut t = format!("{VERZIA} {:016x} {teraz}\n", self.ucet);
        for r in riadky {
            t.push_str(&riadok_textom(r));
            t.push('\n');
        }
        let c = self.cesta(meno);
        let docasny = c.with_extension("txt.novy");
        fs::write(&docasny, t)?;
        fs::rename(&docasny, &c)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn unik_tam_a_spat() {
        for t in ["", "a\tb", "x\\ty", "riadok\nďalší\r", "\\", "koniec\\"] {
            assert_eq!(bez_uniku(&unik(t)), t);
        }
        let r = vec!["1".to_string(), "Film\tA".into(), String::new(), "č\\n".into()];
        assert_eq!(riadok_z_textu(&riadok_textom(&r)), r);
        assert_eq!(meno_suboru("filmy-12/../x"), "filmy-12____x.txt");
    }

    #[test]
    fn platnost_a_ucet() {
        let d = std::env::temp_dir().join(format!("orchidea-stahovac-pamat-{}", std::process::id()));
        let p = Pamat::nova(&d, 0xabc);
        let r = vec![vec!["1".to_string(), "Prvá".into()]];
        p.uloz("kategorie", 1000, &r).unwrap();
        assert_eq!(p.nacitaj("kategorie", 1000 + PLATNOST_S), Some(r.clone()));
        assert_eq!(p.nacitaj("kategorie", 1001 + PLATNOST_S), None, "staršie ako 12 h");
        assert_eq!(Pamat::nova(&d, 0xabd).nacitaj("kategorie", 1000), None, "iný účet");
        assert_eq!(p.nacitaj("ine", 1000), None);
        let _ = fs::remove_dir_all(&d);
    }
}

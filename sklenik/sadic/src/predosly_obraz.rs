//! **H447 (vlákno A, 25. 12. 2026) – nastavenia z predošlého obrazu u používateľa** (vlastník: „nie je tam ani adresa
//! IPTV, ja to nejdem vypisovať, na to je automatizácia“). Keď sa v Zapisovači vyberie **nový obraz z CI** (nie
//! `…-pouzivatel.img`) a polia IPTV a S3 sú prázdne, okno samo nájde **najnovší** (podľa času zmeny) obraz u
//! používateľa ([`najdi`]) a z neho prevezme server IPTV, používateľa, **heslo** (do poľa sa nikdy neukáže – len
//! nápoveda „●●●●●● (z predošlého obrazu)“), adresu servera S3, obec pre počasie a jazyk krabičky.
//!
//! - **Kde sa hľadá** ([`priecinky_hladania`]): priečinok vybraného obrazu a jeho podpriečinky, rodičovský priečinok a
//!   jeho podpriečinky (jedna úroveň) – typicky `OBRAZY\SKUSKA …\sklenik-rpi-pouzivatel.img`.
//! - **Čo človek v okne zmení, má prednosť** ([`dopln_iptv`]): heslo z predošlého obrazu sa použije, len keď server
//!   a používateľ v okne sú prázdne alebo rovnaké ako v predošlom obraze (ten istý účet); iný server → nič sa nemieša.
//! - **Súkromie:** hodnoty nikdy do denníka, stavového riadku ani `Debug` – okno povie len meno priečinka a súboru
//!   ([`popis`]).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::kluc_pouzivatela::POLIA_IPTV;
use crate::nastavenie_krabicky::Hodnoty;
use crate::obraz_pouzivatela as op;

/// Najviac toľko podpriečinkov jedného priečinka sa prezrie (okno nesmie čakať na veľký disk).
const NAJVIAC_PODPRIECINKOV: usize = 256;
/// Najviac toľko kandidátov sa otvorí (od najnovšieho), kým sa nájde obraz s IPTV alebo S3.
const NAJVIAC_OTVORENI: usize = 12;

/// Nastavenia predošlého obrazu u používateľa: cesta, čo okno ukáže ([`op::ZObrazu`] – bez hesla) a hodnoty
/// `API-TOKENY.TXT` vrátane hesla IPTV (len na prípravu nového obrazu). `Debug` hodnoty skryje.
#[derive(Clone, PartialEq)]
pub struct Predosly {
    pub cesta: PathBuf,
    pub z: op::ZObrazu,
    pub tokeny: Hodnoty,
}

impl std::fmt::Debug for Predosly {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Predosly({}, {:?}, {:?})", popis(&self.cesta), self.z, self.tokeny)
    }
}

impl Predosly {
    /// Je v predošlom obraze heslo IPTV (nápoveda poľa hesla).
    pub fn ma_heslo(&self) -> bool {
        self.tokeny.hodnota("iptv_heslo").is_some()
    }
}

/// Je meno súboru obraz u používateľa (`…pouzivatel….img`, veľkosť písmen nehrá rolu; `….img.cast` nie)?
pub fn je_kandidat(meno: &str) -> bool {
    let m = meno.to_lowercase();
    m.ends_with(".img") && m.contains("pouzivatel")
}

/// Priečinky, v ktorých sa hľadá predošlý obraz u používateľa (bez opakovania, v poradí): priečinok obrazu, jeho
/// podpriečinky, rodičovský priečinok a jeho podpriečinky. Obraz bez priečinka → nič.
pub fn priecinky_hladania(obraz: &Path) -> Vec<PathBuf> {
    let Some(d) = op::priecinok_vyberu(Some(obraz)) else { return Vec::new() };
    let mut v = vec![d.clone()];
    v.extend(podpriecinky(&d));
    if let Some(r) = d.parent().filter(|r| !r.as_os_str().is_empty()) {
        v.push(r.to_path_buf());
        v.extend(podpriecinky(r));
    }
    let mut bez = Vec::with_capacity(v.len());
    for p in v {
        if !bez.contains(&p) {
            bez.push(p);
        }
    }
    bez
}

fn podpriecinky(d: &Path) -> Vec<PathBuf> {
    let Ok(r) = std::fs::read_dir(d) else { return Vec::new() };
    let mut v: Vec<PathBuf> = r
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .take(NAJVIAC_PODPRIECINKOV)
        .collect();
    v.sort();
    v
}

/// Súbory obrazov u používateľa v `priecinky` s časom zmeny (bez `vynechat` – práve vybraného obrazu).
pub fn kandidati(priecinky: &[PathBuf], vynechat: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut v = Vec::new();
    for d in priecinky {
        let Ok(r) = std::fs::read_dir(d) else { continue };
        for e in r.flatten() {
            let p = e.path();
            if p == vynechat || !je_kandidat(&e.file_name().to_string_lossy()) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.is_file() {
                v.push((p, m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
            }
        }
    }
    v
}

/// Kandidáti od najnovšieho (čas zmeny); pri rovnakom čase podľa cesty (stále rovnaké poradie).
pub fn od_najnovsieho(mut v: Vec<(PathBuf, SystemTime)>) -> Vec<PathBuf> {
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.into_iter().map(|(p, _)| p).collect()
}

/// Nastavenia jedného obrazu u používateľa zo súboru; obraz bez IPTV aj bez S3 (nič na prevzatie) → `None`.
pub fn nacitaj(cesta: &Path) -> Option<Predosly> {
    let mut f = std::fs::File::open(cesta).ok()?;
    let z = op::nacitaj_z_obrazu(&mut f)?;
    if !z.iptv && z.s3_adresa.is_none() {
        return None;
    }
    let tokeny = op::tokeny_z_obrazu(&mut f);
    Some(Predosly { cesta: cesta.to_path_buf(), z, tokeny })
}

/// **Najnovší predošlý obraz u používateľa** pre vybraný `obraz` ([`priecinky_hladania`], [`od_najnovsieho`]) – prvý
/// od najnovšieho, ktorý má IPTV alebo S3. Nič → `None` (okno nič nemení).
pub fn najdi(obraz: &Path) -> Option<Predosly> {
    od_najnovsieho(kandidati(&priecinky_hladania(obraz), obraz))
        .into_iter()
        .take(NAJVIAC_OTVORENI)
        .find_map(|p| nacitaj(&p))
}

/// **IPTV na prípravu nového obrazu** (`okno` = polia hlavnej záložky v poradí [`POLIA_IPTV`], `predosly` = tokeny
/// predošlého obrazu): ak server a používateľ v okne sú prázdne alebo rovnaké ako v predošlom obraze (ten istý účet),
/// prázdne polia – aj heslo – sa doplnia z predošlého obrazu; inak (človek zadal iný server alebo používateľa) ostane
/// okno bez zmeny. Vyplnené pole okna má vždy prednosť.
pub fn dopln_iptv(okno: &[String; 3], predosly: &Hodnoty) -> [String; 3] {
    let p = POLIA_IPTV.map(|id| predosly.hodnota(id).unwrap_or("").to_string());
    if p.iter().all(String::is_empty) {
        return okno.clone();
    }
    let o = okno.clone().map(|t| t.trim().to_string());
    let ten_isty = (0..2).all(|i| o[i].is_empty() || o[i] == p[i]);
    if !ten_isty {
        return okno.clone();
    }
    std::array::from_fn(|i| if o[i].is_empty() { p[i].clone() } else { okno[i].clone() })
}

/// **H457 – IPTV hlavnej záložky na prípravu obrazu:** `bez_iptv` („Bez IPTV“ zaškrtnuté) → nič (ani z okna, ani
/// z predošlého obrazu); inak pri predvyplnení z predošlého obrazu ([`dopln_iptv`]) doplnené prázdne polia, bez neho
/// okno.
pub fn iptv_na_pripravu(okno: &[String; 3], predosly: Option<&Hodnoty>, bez_iptv: bool) -> [String; 3] {
    if bez_iptv {
        return Default::default();
    }
    match predosly {
        Some(p) => dopln_iptv(okno, p),
        None => okno.clone(),
    }
}

/// **H457 – hodnoty karty Setup pre „Pre používateľa“:** `setup` = polia karty Setup (aj vyplnené z PC – DPAPI),
/// IPTV z hlavnej záložky ([`iptv_na_pripravu`], [`crate::kluc_pouzivatela::s_iptv`]); pri `bez_iptv` navyše bez
/// všetkých polí `iptv_…` ([`crate::kluc_pouzivatela::bez_iptv`]). S3 a ostatné ostanú.
pub fn hodnoty_pre_pouzivatela(
    setup: &Hodnoty,
    okno: &[String; 3],
    predosly: Option<&Hodnoty>,
    bez_iptv: bool,
) -> Hodnoty {
    let h = crate::kluc_pouzivatela::s_iptv(setup, &iptv_na_pripravu(okno, predosly, bez_iptv));
    if bez_iptv { crate::kluc_pouzivatela::bez_iptv(&h) } else { h }
}

/// Text pre stavový riadok – len meno priečinka a súboru (`SKUSKA 20-12\sklenik-rpi-pouzivatel.img`), nikdy hodnoty.
pub fn popis(cesta: &Path) -> String {
    let subor = cesta.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
    match cesta.parent().and_then(Path::file_name) {
        Some(d) => format!("{}{}{subor}", d.to_string_lossy(), std::path::MAIN_SEPARATOR),
        None => subor,
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::time::Duration;

    fn h(p: &[(&'static str, &str)]) -> Hodnoty {
        let mut v = Hodnoty::default();
        for (k, x) in p {
            v.nastav(k, x);
        }
        v
    }

    fn s(a: &str, b: &str, c: &str) -> [String; 3] {
        [a.into(), b.into(), c.into()]
    }

    #[test]
    fn h447_kandidat_podla_mena() {
        assert!(je_kandidat("sklenik-rpi-pouzivatel.img"));
        assert!(je_kandidat("ORCHIDEA 20-12-POUZIVATEL.IMG"));
        assert!(je_kandidat("sklenik-rpi-pouzivatel (2).img"));
        assert!(!je_kandidat("sklenik-rpi-pouzivatel.img.cast"));
        assert!(!je_kandidat("sklenik-rpi.img"));
        assert!(!je_kandidat("sklenik-rpi-pouzivatel.zip"));
    }

    #[test]
    fn h447_najnovsi_podla_casu_zmeny() {
        let t = |s: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
        let v = vec![
            (PathBuf::from("a/stary-pouzivatel.img"), t(100)),
            (PathBuf::from("b/novy-pouzivatel.img"), t(300)),
            (PathBuf::from("c/stredny-pouzivatel.img"), t(200)),
            (PathBuf::from("a/rovnaky-pouzivatel.img"), t(300)),
        ];
        let p = od_najnovsieho(v);
        assert_eq!(p[0], PathBuf::from("a/rovnaky-pouzivatel.img"), "rovnaký čas – podľa cesty");
        assert_eq!(p[1], PathBuf::from("b/novy-pouzivatel.img"));
        assert_eq!(p.last().unwrap(), &PathBuf::from("a/stary-pouzivatel.img"));
        assert!(od_najnovsieho(Vec::new()).is_empty());
    }

    /// Prázdne okno → celé IPTV z predošlého obrazu vrátane hesla; ten istý server a používateľ (predvyplnené) →
    /// doplní sa heslo; iný server alebo používateľ → okno bez zmeny; heslo napísané v okne má prednosť.
    #[test]
    fn h447_dopln_iptv() {
        let p =
            h(&[("iptv_adresa", "http://iptv.example:8080"), ("iptv_meno", "m"), ("iptv_heslo", "tajne")]);
        let plne = s("http://iptv.example:8080", "m", "tajne");
        assert_eq!(dopln_iptv(&s("", "", ""), &p), plne);
        assert_eq!(dopln_iptv(&s("http://iptv.example:8080", "m", ""), &p), plne);
        assert_eq!(dopln_iptv(&s(" http://iptv.example:8080 ", "", ""), &p)[2], "tajne");
        assert_eq!(dopln_iptv(&s("http://iny.example", "m", ""), &p), s("http://iny.example", "m", ""));
        assert_eq!(dopln_iptv(&s("http://iptv.example:8080", "iny", ""), &p)[2], "");
        assert_eq!(dopln_iptv(&s("", "", "nove"), &p), s("http://iptv.example:8080", "m", "nove"));
        // predošlý obraz bez IPTV (len S3) – okno bez zmeny
        assert_eq!(dopln_iptv(&s("a", "", ""), &h(&[("s3_adresa", "http://s3.example")])), s("a", "", ""));
        // zoznam M3U bez používateľa a hesla
        let m3u = h(&[("iptv_adresa", "http://iptv.example/zoznam.m3u")]);
        assert_eq!(dopln_iptv(&s("", "", ""), &m3u), s("http://iptv.example/zoznam.m3u", "", ""));
    }

    /// **H457 – „Bez IPTV“:** predošlý obraz aj nastavenia z PC (DPAPI v poliach karty Setup) majú IPTV, okno tiež
    /// (predvyplnené) – výsledné hodnoty aj text `API-TOKENY.TXT` sú bez IPTV (server, používateľ, heslo, XMLTV),
    /// adresa S3 (Kinovňa) a ostatné tokeny ostanú. Bez voľby sa IPTV doplní ako doteraz (H447).
    #[test]
    fn h457_bez_iptv_nic_nedoplni() {
        let predosly = h(&[
            ("iptv_adresa", "http://iptv.example:8080"),
            ("iptv_meno", "m"),
            ("iptv_heslo", "tajne"),
            ("s3_adresa", "http://kinovna.example:8096"),
        ]);
        let dpapi = h(&[
            ("iptv_adresa", "http://iptv.example:8080"),
            ("iptv_meno", "m"),
            ("iptv_heslo", "tajne"),
            ("iptv_xmltv", "http://iptv.example:8080/xmltv.php?username=m&password=tajne"),
            ("tmdb", "token"),
        ]);
        let okno = s("http://iptv.example:8080", "m", "");
        assert_eq!(iptv_na_pripravu(&okno, Some(&predosly), true), s("", "", ""));
        assert_eq!(iptv_na_pripravu(&s("", "", ""), Some(&predosly), true), s("", "", ""));
        assert_eq!(iptv_na_pripravu(&okno, None, true), s("", "", ""));
        assert_eq!(iptv_na_pripravu(&okno, Some(&predosly), false)[2], "tajne", "bez voľby ako H447");
        assert_eq!(iptv_na_pripravu(&okno, None, false), okno);
        for (okno, pred) in
            [(okno.clone(), Some(&predosly)), (s("", "", ""), Some(&predosly)), (okno.clone(), None)]
        {
            let hod = hodnoty_pre_pouzivatela(&dpapi, &okno, pred, true);
            let obraz =
                crate::kluc_pouzivatela::hodnoty_obrazu_pouzivatela(&hod, "http://kinovna.example:8096")
                    .unwrap();
            let t = crate::nastavenie_krabicky::text_tokenov(&obraz).unwrap().unwrap();
            // riadky IPTV bez hodnoty (prázdna šablóna `iptv_adresa=`) môžu byť, hodnota nie
            let s_hodnotou: Vec<&str> = t
                .lines()
                .filter(|r| !r.starts_with('#'))
                .filter_map(|r| r.split_once('='))
                .filter(|(k, v)| crate::obraz_pouzivatela::je_kluc_iptv(k) && !v.trim().is_empty())
                .map(|(k, _)| k)
                .collect();
            assert!(s_hodnotou.is_empty(), "{s_hodnotou:?}");
            assert!(!t.contains("tajne") && !t.contains("iptv.example"));
            assert!(t.contains("s3_adresa=http://kinovna.example:8096"));
            assert!(t.contains("tmdb=token"));
        }
        // bez voľby – IPTV z okna a heslo z predošlého obrazu (H447)
        let hod = hodnoty_pre_pouzivatela(&dpapi, &okno, Some(&predosly), false);
        assert_eq!(hod.hodnota("iptv_heslo"), Some("tajne"));
        assert_eq!(hod.hodnota("iptv_adresa"), Some("http://iptv.example:8080"));
    }

    #[test]
    fn h447_popis_bez_hodnot() {
        let c = Path::new("OBRAZY").join("SKUSKA 20-12").join("sklenik-rpi-pouzivatel.img");
        assert_eq!(popis(&c), format!("SKUSKA 20-12{}sklenik-rpi-pouzivatel.img", std::path::MAIN_SEPARATOR));
        assert_eq!(popis(Path::new("a.img")), "a.img");
    }

    /// Priečinky: obraz v `OBRAZY\SKUSKA 25-12\` → aj súrodenci `SKUSKA …` (podpriečinky rodiča); obraz priamo
    /// v `OBRAZY\` → aj jeho podpriečinky. Opakovanie nie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h447_priecinky_a_kandidati() {
        let koren = std::env::temp_dir().join(format!("sadic-h447-p-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        let obrazy = koren.join("OBRAZY");
        let (stara, nova) = (obrazy.join("SKUSKA 20-12"), obrazy.join("SKUSKA 25-12"));
        std::fs::create_dir_all(&stara).unwrap();
        std::fs::create_dir_all(&nova).unwrap();
        let novy = nova.join("sklenik-rpi.img");
        std::fs::write(&novy, b"x").unwrap();
        std::fs::write(stara.join("sklenik-rpi-pouzivatel.img"), b"x").unwrap();
        std::fs::write(stara.join("sklenik-rpi.img"), b"x").unwrap();
        std::fs::write(stara.join("sklenik-rpi-pouzivatel.img.cast"), b"x").unwrap();
        let p = priecinky_hladania(&novy);
        assert_eq!(p[0], nova);
        assert!(p.contains(&obrazy) && p.contains(&stara));
        assert_eq!(p.iter().filter(|x| **x == nova).count(), 1, "bez opakovania");
        let k = kandidati(&p, &novy);
        assert_eq!(k.len(), 1, "{k:?}");
        assert_eq!(k[0].0, stara.join("sklenik-rpi-pouzivatel.img"));
        // obraz priamo v OBRAZY – podpriečinky SKUSKA … tiež
        let v_obrazoch = obrazy.join("sklenik-rpi.img");
        std::fs::write(&v_obrazoch, b"x").unwrap();
        assert_eq!(kandidati(&priecinky_hladania(&v_obrazoch), &v_obrazoch).len(), 1);
        // neplatný obraz (nie FAT) sa preskočí – nič na prevzatie
        assert!(najdi(&novy).is_none());
        let _ = std::fs::remove_dir_all(&koren);
    }
}

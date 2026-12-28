//! **História TV programu na disku** – program odvysielaných relácií ostáva **natrvalo** (zadanie vlastníka 28. 12.:
//! „TV program s 30-dňovou históriou, ktorú budeme ukladať, dáta nebudeme mazať“). Služba posiela len niekoľko dní
//! dozadu, stanica však môže mať archív až 30 dní – starší deň, ktorý sme raz videli, sa preto berie z disku a server
//! sa naň **už nikdy nepýta** (ohľaduplnosť k serverom).
//!
//! - priečinok `historia-programu/<stanica>/RRRR-MM.txt` – mesiac v jednom súbore, riadok = relácia (rovnaký zápis
//!   ako vyrovnávacia pamäť, bez adries a účtu),
//! - stanica podľa **mena**, nie podľa čísla ani účtu: zmena adresy servera, hesla alebo účtu históriu nestratí,
//! - ukladá sa celý program, aj budúci: keď sa aplikácia pár dní nespustí, čo medzitým odvysielali, je už na disku,
//! - spojenie: platí **nový** program; zo starého ostane to, čo nový nepokrýva (časovo sa neprekrýva); zrušená
//!   budúca relácia vnútri rozsahu nového programu sa nevráti,
//! - súbor sa prepíše len pri zmene, cez dočasný súbor (výpadok prúdu nezničí uložený mesiac); **nič sa nemaže**.

use crate::katalog::{r_relacia, relacia_r};
use crate::pamat::{riadok_textom, riadok_z_textu};
use lyra_iptv::Relacia;
use orchidea_pomocky::datum::datum_z_dni;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Priečinok histórie v priečinku aplikácie.
pub const PRIECINOK: &str = "historia-programu";
/// Koľko dní dozadu sa z histórie číta (na disku ostáva všetko).
pub const DNI_DOZADU: i64 = 31;
const HLAVICKA: &str = "ORCHIDEA-PROGRAM 1";
const DEN: i64 = 86_400;

/// História programu všetkých staníc.
#[derive(Debug, Clone)]
pub struct HistoriaProgramu {
    priecinok: PathBuf,
}

/// Priečinok stanice z jej mena: malé písmená bez diakritiky a číslice, ostatné `-` („SK | Vymyslená HD“ →
/// `sk-vymyslena-hd`). Prázdne meno nemá históriu.
fn priecinok_stanice(meno: &str) -> Option<String> {
    let mut v = String::new();
    for c in lyra_iptv::bez_diakritiky(meno).chars() {
        // „+“ rozlišuje posunutú stanicu („Vymyslená +1“)
        if c.is_alphanumeric() || c == '+' {
            v.push(c);
        } else if !v.is_empty() && !v.ends_with('-') {
            v.push('-');
        }
    }
    let v: String = v.trim_end_matches('-').chars().take(80).collect();
    // predpona „s-“ vylúči vyhradené mená Windows (con, nul, com1 …)
    (!v.is_empty()).then(|| format!("s-{v}"))
}

/// Meno súboru mesiaca (UTC) relácie.
fn mesiac(t: i64) -> String {
    let (r, m, _) = datum_z_dni(t.div_euclid(DEN));
    format!("{r:04}-{m:02}.txt")
}

/// Koniec relácie (bez konca = začiatok).
fn koniec(r: &Relacia) -> i64 {
    r.koniec.unwrap_or(r.zaciatok).max(r.zaciatok + 1)
}

/// Nový program doplnený zo starého o to, čo nový nepokrýva; výsledok zoradený podľa začiatku.
pub fn spoj(novy: &[Relacia], stary: &[Relacia], teraz: i64) -> Vec<Relacia> {
    let mut v: Vec<Relacia> = novy.to_vec();
    v.sort_by_key(|r| r.zaciatok);
    v.dedup_by_key(|r| r.zaciatok);
    let rozsah = v.first().map(|r| r.zaciatok).zip(v.iter().map(koniec).max());
    // relácie sa v programe neprekrývajú, stačí najväčší koniec pred daným začiatkom
    let konce: Vec<i64> = v
        .iter()
        .scan(i64::MIN, |m, r| {
            *m = (*m).max(koniec(r));
            Some(*m)
        })
        .collect();
    let doplnok: Vec<Relacia> = stary
        .iter()
        .filter(|s| {
            let (od, po) = (s.zaciatok, koniec(s));
            // relácie nového programu, ktoré začínajú pred koncom starej; prekrytie = niektorá končí po jej začiatku
            let i = v.partition_point(|r| r.zaciatok < po);
            if i > 0 && konce[i - 1] > od {
                return false;
            }
            let zrusena = od >= teraz && rozsah.is_some_and(|(a, b)| od >= a && od < b);
            !zrusena
        })
        .cloned()
        .collect();
    v.extend(doplnok);
    v.sort_by_key(|r| r.zaciatok);
    v.dedup_by_key(|r| r.zaciatok);
    v
}

impl HistoriaProgramu {
    /// História v priečinku aplikácie (vedľa vyrovnávacej pamäte `pamat`).
    pub fn vedla_pamate(pamat: &Path) -> HistoriaProgramu {
        HistoriaProgramu { priecinok: pamat.parent().unwrap_or(pamat).join(PRIECINOK) }
    }

    /// Má stanica uloženú históriu?
    pub fn ma(&self, stanica: &str) -> bool {
        priecinok_stanice(stanica).is_some_and(|p| self.priecinok.join(p).is_dir())
    }

    fn citaj_mesiac(cesta: &Path) -> Vec<Relacia> {
        let Ok(t) = std::fs::read_to_string(cesta) else { return Vec::new() };
        let mut riadky = t.lines();
        // novšia verzia zápisu sa neprečíta (a neprepíše – pozri `uloz_mesiac`)
        if riadky.next() != Some(HLAVICKA) {
            return Vec::new();
        }
        riadky.filter_map(|r| relacia_r(&riadok_z_textu(r))).collect()
    }

    fn uloz_mesiac(cesta: &Path, v: &[&Relacia]) -> std::io::Result<()> {
        let mut t = format!("{HLAVICKA}\n");
        for r in v {
            t.push_str(&riadok_textom(&r_relacia(r)));
            t.push('\n');
        }
        match std::fs::read_to_string(cesta) {
            Ok(s) if s == t => return Ok(()),
            // súbor novšej verzie aplikácie ostane, ako je
            Ok(s) if !s.is_empty() && !s.starts_with(&format!("{HLAVICKA}\n")) => return Ok(()),
            _ => {}
        }
        let docasny = cesta.with_extension("txt.novy");
        std::fs::write(&docasny, t)?;
        std::fs::rename(&docasny, cesta)
    }

    /// Uložený program stanice od `od` (sekundy UTC).
    pub fn nacitaj(&self, stanica: &str, od: i64) -> Vec<Relacia> {
        let Some(p) = priecinok_stanice(stanica) else { return Vec::new() };
        let prvy = mesiac(od);
        let Ok(subory) = std::fs::read_dir(self.priecinok.join(p)) else { return Vec::new() };
        let mut mena: Vec<PathBuf> = subory
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|c| c.extension().is_some_and(|x| x == "txt"))
            .filter(|c| c.file_name().is_some_and(|m| *m.to_string_lossy() >= *prvy.as_str()))
            .collect();
        mena.sort();
        let mut v: Vec<Relacia> = mena.iter().flat_map(|c| Self::citaj_mesiac(c)).collect();
        v.retain(|r| koniec(r) > od);
        v.sort_by_key(|r| r.zaciatok);
        v
    }

    /// Spojí nový program stanice s uloženým a výsledok uloží; vráti program za posledných [`DNI_DOZADU`] dní a dopredu.
    pub fn dopln(&self, stanica: &str, novy: &[Relacia], teraz: i64) -> Vec<Relacia> {
        let od = teraz - DNI_DOZADU * DEN;
        let Some(p) = priecinok_stanice(stanica) else { return novy.to_vec() };
        // celý prvý mesiac – aj dni pred hranicou, aby sa pri zápise mesiaca nič nestratilo
        let od_mesiaca = zaciatok_mesiaca(od.min(novy.iter().map(|r| r.zaciatok).min().unwrap_or(od)));
        let vsetko = spoj(novy, &self.nacitaj_cele(stanica, od_mesiaca), teraz);
        let mut mesiace: BTreeMap<String, Vec<&Relacia>> = BTreeMap::new();
        for r in &vsetko {
            mesiace.entry(mesiac(r.zaciatok)).or_default().push(r);
        }
        let d = self.priecinok.join(p);
        if !vsetko.is_empty() && std::fs::create_dir_all(&d).is_ok() {
            for (m, v) in &mesiace {
                // neúspešný zápis nie je chyba pre človeka – program sa ukáže a nabudúce sa uloží
                let _ = Self::uloz_mesiac(&d.join(m), v);
            }
        }
        vsetko.into_iter().filter(|r| koniec(r) > od).collect()
    }

    /// Ako [`Self::nacitaj`], ale podľa začiatku relácie (celé mesiace na prepis).
    fn nacitaj_cele(&self, stanica: &str, od: i64) -> Vec<Relacia> {
        self.nacitaj(stanica, od).into_iter().filter(|r| r.zaciatok >= od).collect()
    }
}

/// Začiatok mesiaca (UTC), do ktorého čas patrí.
fn zaciatok_mesiaca(t: i64) -> i64 {
    let (r, m, _) = datum_z_dni(t.div_euclid(DEN));
    orchidea_pomocky::datum::dni_z_datumu(r, m, 1) * DEN
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::katalog::relacia;

    const T: i64 = 1_798_329_600; // 27. 12. 2026 0:00 UTC

    fn r(od_h: i64, do_h: i64, n: &str) -> Relacia {
        relacia(T + od_h * 3600, Some(T + do_h * 3600), n, true)
    }

    fn mena(v: &[Relacia]) -> Vec<&str> {
        v.iter().map(|r| r.nazov.as_str()).collect()
    }

    fn priecinok(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-historia-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn spojenie_novy_ma_prednost() {
        let stary =
            [r(-48, -47, "predvčerom"), r(-3, -2, "starý názov"), r(5, 6, "zrušená"), r(30, 31, "ďaleká")];
        let novy = [r(-3, -2, "nový názov"), r(1, 2, "dnes"), r(8, 9, "večer")];
        let v = spoj(&novy, &stary, T);
        // odvysielaná mimo nového programu ostane; rovnaký čas = nový; budúca zrušená preč; za rozsahom ostane
        assert_eq!(mena(&v), ["predvčerom", "nový názov", "dnes", "večer", "ďaleká"]);
        // posunutý začiatok sa prekrýva – stará preč
        let v = spoj(&[r(-3, -1, "posunutá")], &[r(-2, 0, "stará")], T);
        assert_eq!(mena(&v), ["posunutá"]);
        // odvysielaná v diere nového programu ostane (server ju už nepošle)
        let v = spoj(&[r(-10, -9, "a"), r(-1, 0, "c")], &[r(-6, -5, "b")], T);
        assert_eq!(mena(&v), ["a", "b", "c"]);
        // prázdny program zo servera nič nezmaže
        assert_eq!(spoj(&[], &stary, T).len(), 4);
    }

    #[test]
    fn mesiac_dozadu_a_nic_sa_nemaze() {
        let d = priecinok("mesiac");
        let h = HistoriaProgramu::vedla_pamate(&d.join("pamat"));
        let st = "SK | Vymyslená HD";
        assert!(!h.ma(st));
        // každý deň server pošle len dnešok a včerajšok; po 40 dňoch je na disku všetkých 40
        for den in 0..40 {
            let t = T - (39 - den) * DEN;
            let novy: Vec<Relacia> = [-1, 0]
                .iter()
                .map(|x| {
                    relacia(t + x * DEN + 3600, Some(t + x * DEN + 7200), &format!("deň {}", den + x), true)
                })
                .collect();
            h.dopln(st, &novy, t);
        }
        assert!(h.ma(st));
        let v = h.dopln(st, &[], T);
        assert_eq!(v.len(), 32, "31 dní dozadu a dnešok");
        assert_eq!(v[0].zaciatok, T - 31 * DEN + 3600);
        assert_eq!(h.nacitaj(st, 0).len(), 41, "na disku ostalo všetko, aj staršie ako 31 dní");
        // iné meno = iná stanica; účet ani číslo stanice nehrajú úlohu
        assert!(h.nacitaj("SK | Vymyslená +1", 0).is_empty());
        let subory: Vec<_> =
            std::fs::read_dir(d.join(PRIECINOK).join("s-sk-vymyslena-hd")).unwrap().collect();
        assert_eq!(subory.len(), 2, "november a december");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn relacia_cez_hranicu_mesiaca_a_novsia_verzia() {
        let d = priecinok("hranica");
        let h = HistoriaProgramu::vedla_pamate(&d.join("pamat"));
        let zac = zaciatok_mesiaca(T);
        let cez = relacia(zac - 1800, Some(zac + 1800), "cez polnoc", true);
        h.dopln("A", std::slice::from_ref(&cez), T);
        assert_eq!(mena(&h.dopln("A", &[], T)), ["cez polnoc"]);
        assert_eq!(h.nacitaj("A", 0).len(), 1, "opakované spojenie reláciu nezdvojí ani nestratí");
        // súbor novšej verzie sa neprepíše
        let c = d.join(PRIECINOK).join("s-a").join(mesiac(T));
        std::fs::write(&c, "ORCHIDEA-PROGRAM 2\nx\n").unwrap();
        h.dopln("A", &[r(1, 2, "nová")], T);
        assert!(std::fs::read_to_string(&c).unwrap().starts_with("ORCHIDEA-PROGRAM 2"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mena_priecinkov() {
        assert_eq!(priecinok_stanice("SK | Vymyslená HD").as_deref(), Some("s-sk-vymyslena-hd"));
        assert_eq!(priecinok_stanice("CON").as_deref(), Some("s-con"));
        assert_eq!(priecinok_stanice("../..\\x").as_deref(), Some("s-x"));
        assert_eq!(priecinok_stanice(" | "), None);
        assert_ne!(priecinok_stanice("Vymyslená"), priecinok_stanice("Vymyslená +1"));
    }
}

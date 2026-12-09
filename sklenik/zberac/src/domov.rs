//! **H162 (9. 12. 2026) – meno a ikona dlaždíc S3 a S2 na Domove, strana zberača.** Vlastník ich nastaví **raz pre
//! všetky krabičky** v priečinku meraní na PC (`MERANIA\_domov\S3\APLIKACIA.TXT`, `IKONA.PNG|JPG|JPEG`, to isté pre
//! `S2`); balík, limity a odtlačok sú v KORENIACH ([`sklenik_korene::domov`]).
//!
//! - **Zdroj pravdy je PC.** Zberač na PC zloží balík z `_domov` ([`kd::zo_priecinka`] – len `S2/` a `S3/`, len
//!   `APLIKACIA.TXT` ≤ 4 KiB a ikona ≤ 1 MiB s podpisom PNG/JPEG – `IKONA.*`, inak jediný alebo najnovší obrázok
//!   ([`kd::vyber_ikonu`]), skryté súbory nie, `_ikony-na-vyber` nie) a drží
//!   ho v pamäti, kým sa nezmení podpis priečinka (veľkosti a časy súborov – [`kd::podpis`]); obsah sa teda číta len
//!   po zmene. **Na PC sa nič nevytvára ani nemaže** – `_domov` zberač len číta a synchronizácia meraní ho vynecháva
//!   ([`crate::synchronizacia::len_na_pc`] – oba smery, len PC; server ho od starého PC prijíma ako doteraz – H167):
//!   zmenený text by inak na PC priniesol kópiu `.zo-servera`.
//! - **PC → server** ([`Domov::posli_serveru`]): pri každej synchronizácii (raz za minútu) sa PC opýta na odtlačok
//!   balíka servera ([`kd::ZIADOST_ODTLACOK`]) a pri rozdiele pošle celý balík ([`kd::ZIADOST_NASTAV`]). Prázdny
//!   alebo chýbajúci `_domov` = balík „nič“ – aj ten sa pošle (krabičky potom použijú kartu a balík .deb).
//! - **Server** si posledný balík uloží do **dvoch slotov** v priečinku [`ULOZENY`] v koreni MERANIA servera –
//!   mimo zrkadleného stromu (synchronizácia ho nevidí, na PC nikdy nepríde) a odolne voči výpadku napájania
//!   ([`kd::uloz_slot`]). Po reštarte ho prečíta zo slotu; keď PC nebeží, krabičky dostanú posledný balík od PC.
//! - **Zberač → krabička** ([`Domov::odpoved_krabicke`]): krabička pošle odtlačok, ktorý má; rovnaký → prázdna
//!   odpoveď (bez zmeny), inak celý balík. Server, ktorému PC ešte nič neposlalo, odpovedá „bez zmeny“. Keď server
//!   nebeží a krabičkám odpovedá PC (A11), dáva balík PC priamo.
//!
//! **Súkromie:** do okna a denníka len [`sklenik_korene::domov::Balik::popis`] (meno áno/nie, rozmer ikony) a
//! odtlačok 8 znakov – nikdy meno ani ikona.

use std::path::Path;
use std::sync::{Arc, Mutex};

use sklenik_korene::domov as kd;
use sklenik_korene::zber::Sprava;

/// Server: priečinok s dvoma slotmi posledného balíka od PC v koreni MERANIA servera – meno s bodkou je mimo
/// synchronizácie (`synchronizacia::vynechat`), na PC sa nikdy neprenesie.
pub const ULOZENY: &str = ".domov-od-pc";

/// Balík, ktorý zberač práve dáva: zápis, odtlačok a riadok bez obsahu.
#[derive(Clone)]
pub struct Aktualny {
    pub zapis: Arc<Vec<u8>>,
    pub odtlacok: String,
    /// [`kd::Balik::popis`] a odmietnuté súbory (bez obsahu)
    pub popis: String,
}

impl std::fmt::Debug for Aktualny {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Aktualny({}, {})", kd::kratky(&self.odtlacok), self.popis)
    }
}

impl Aktualny {
    /// `popis` – [`kd::Balik::popis`] alebo na PC [`kd::ZPriecinka::popis`] (aj výber ikony a odmietnuté).
    fn z_baliku(b: &kd::Balik, popis: String) -> Aktualny {
        let zapis = b.do_bajtov();
        Aktualny { odtlacok: kd::odtlacok(&zapis), zapis: Arc::new(zapis), popis }
    }
}

#[derive(Debug, Default)]
struct Pamat {
    /// PC: podpis priečinka `_domov`, z ktorého je `balik`
    podpis: Option<Vec<(String, u64, u128)>>,
    balik: Option<Aktualny>,
    /// server: slot už prečítaný
    nacitane: bool,
}

/// Vyrovnávacia pamäť balíka `_domov` zberača (PC: z priečinka, server: zo slotu).
#[derive(Debug, Default)]
pub struct Domov {
    pamat: Mutex<Pamat>,
}

impl Domov {
    /// Balík, ktorý zberač dáva. PC: vždy (aj „nič“) – prečíta sa len pri zmene podpisu priečinka. Server: posledný
    /// od PC zo slotu, `None` = PC ešte nič neposlalo.
    pub fn aktualny(&self, koren: &Path, server: bool) -> Option<Aktualny> {
        let mut p = self.pamat.lock().unwrap_or_else(|e| e.into_inner());
        if server {
            if !p.nacitane {
                p.nacitane = true;
                p.balik =
                    kd::citaj_slot(&koren.join(ULOZENY)).map(|(b, _)| Aktualny::z_baliku(&b, b.popis()));
            }
        } else {
            let podpis = kd::podpis(koren);
            if p.podpis.as_ref() != Some(&podpis) || p.balik.is_none() {
                let z = kd::zo_priecinka(koren);
                p.balik = Some(Aktualny::z_baliku(&z.balik, z.popis()));
                p.podpis = Some(podpis);
            }
        }
        p.balik.clone()
    }

    /// Odpoveď na [`kd::ZIADOST`] krabičky: bajty (prázdne = bez zmeny) a `Some(aktualny)`, keď išiel celý balík.
    pub fn odpoved_krabicke(&self, koren: &Path, server: bool, s: &Sprava) -> (Vec<u8>, Option<Aktualny>) {
        let ma = s.pole(kd::POLE_ODTLACKU).unwrap_or("").trim();
        let a = self.aktualny(koren, server);
        let d = kd::odpoved_krabicke(a.as_ref().map(|a| (a.zapis.as_slice(), a.odtlacok.as_str())), ma);
        let poslany = (!d.is_empty()).then_some(a).flatten();
        (d, poslany)
    }

    /// Server: odtlačok posledného balíka od PC (prázdny = nič).
    pub fn odtlacok_servera(&self, koren: &Path) -> String {
        self.aktualny(koren, true).map(|a| a.odtlacok).unwrap_or_default()
    }

    /// Server: balík od PC ([`kd::ZIADOST_NASTAV`]) – overí ho, pri zmene uloží do slotu. Vráti (odtlačok na
    /// serveri, `Some(aktualny)` keď sa uložil). Chyba je pevný text bez obsahu.
    pub fn prijmi_od_pc(&self, koren: &Path, obsah: &[u8]) -> Result<(String, Option<Aktualny>), String> {
        let b = kd::Balik::z_bajtov(obsah).map_err(|e| format!("balík _domov odmietnutý – {e}"))?;
        let novy = Aktualny::z_baliku(&b, b.popis());
        if self.aktualny(koren, true).is_some_and(|a| a.odtlacok == novy.odtlacok) {
            return Ok((novy.odtlacok, None));
        }
        kd::uloz_slot(&koren.join(ULOZENY), &b.do_bajtov())
            .map_err(|e| format!("balík _domov sa nedá uložiť ({})", e.kind()))?;
        let mut p = self.pamat.lock().unwrap_or_else(|e| e.into_inner());
        p.balik = Some(novy.clone());
        p.nacitane = true;
        Ok((novy.odtlacok.clone(), Some(novy)))
    }

    /// PC → server pri synchronizácii: pri inom odtlačku na serveri pošle celý balík (aj „nič“). Vráti
    /// `Some(aktualny)`, keď sa odovzdal. Starší server žiadosť nepozná → chyba (do denníka raz).
    pub fn posli_serveru<S: crate::synchronizacia::Server>(
        &self,
        sv: &mut S,
        koren: &Path,
    ) -> Result<Option<Aktualny>, String> {
        let Some(a) = self.aktualny(koren, false) else { return Ok(None) };
        let t = sv.text(&Sprava::nova().s("ziadost", kd::ZIADOST_ODTLACOK))?;
        let na_serveri = kd::odtlacok_z_odpovede(&t)
            .ok_or_else(|| "server zberača ešte nepozná _domov (staršia verzia)".to_string())?;
        if na_serveri == a.odtlacok {
            return Ok(None);
        }
        let r = sv.text(&Sprava::nova().s("ziadost", kd::ZIADOST_NASTAV).s_obsahom(a.zapis.to_vec()))?;
        match kd::odtlacok_z_odpovede(&r) {
            Some(o) if o == a.odtlacok => Ok(Some(a)),
            Some(_) => Err("server zberača balík _domov neprijal (iný odtlačok)".into()),
            None => Err("server zberača balík _domov odmietol".into()),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::fs;

    /// Dočasný priečinok skúšky – vo WebAssembly (WASI) v pracovnom priečinku (temp_dir tam nie je).
    fn docasny(meno: &str) -> std::path::PathBuf {
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("orchidea-zberac-domov-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    pub fn png(s: u32, v: u32) -> Vec<u8> {
        let mut d = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        d.extend_from_slice(b"IHDR");
        d.extend_from_slice(&s.to_be_bytes());
        d.extend_from_slice(&v.to_be_bytes());
        d.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        d
    }

    /// Všetky súbory pod `d` (relatívne cesty, veľkosť) – na PC sa nič nevytvorí ani nezmaže.
    fn subory(d: &Path) -> Vec<(String, u64)> {
        fn prejdi(d: &Path, k: &Path, v: &mut Vec<(String, u64)>) {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    prejdi(&p, k, v);
                } else {
                    v.push((
                        p.strip_prefix(k).unwrap().to_string_lossy().to_string(),
                        p.metadata().unwrap().len(),
                    ));
                }
            }
        }
        let mut v = Vec::new();
        prejdi(d, d, &mut v);
        v.sort();
        v
    }

    #[test]
    fn pc_cita_len_pri_zmene_a_odpoveda_len_pri_inom_odtlacku() {
        let k = docasny("pc");
        let d = Domov::default();
        let nic = d.aktualny(&k, false).unwrap();
        assert_eq!(nic.odtlacok, kd::Balik::default().odtlacok(), "bez _domov = nič");
        let s3 = k.join("_domov").join("S3");
        fs::create_dir_all(&s3).unwrap();
        fs::write(s3.join("APLIKACIA.TXT"), "\u{feff}meno=Kino\r\n").unwrap();
        fs::write(s3.join("IKONA.PNG"), png(64, 64)).unwrap();
        let a = d.aktualny(&k, false).unwrap();
        assert_ne!(a.odtlacok, nic.odtlacok);
        assert_eq!(a.popis, "S2 nič · S3 meno áno, ikona 64×64 · S3 ikona: IKONA");
        // krabička bez balíka dostane celý, s rovnakým nič
        let (b, poslany) = d.odpoved_krabicke(&k, false, &Sprava::nova().s(kd::POLE_ODTLACKU, ""));
        assert_eq!(b, *a.zapis);
        assert!(poslany.is_some());
        let (b, poslany) = d.odpoved_krabicke(&k, false, &Sprava::nova().s(kd::POLE_ODTLACKU, &a.odtlacok));
        assert!(b.is_empty() && poslany.is_none());
        assert!(!format!("{a:?}").contains("Kino"));
    }

    /// Server bez balíka od PC odpovedá „bez zmeny“; balík od PC uloží do slotu mimo zrkadleného stromu a po reštarte
    /// (nový `Domov`) ho dáva ďalej.
    #[test]
    fn server_uklada_a_po_restarte_dava_posledny() {
        let k = docasny("server");
        let d = Domov::default();
        assert_eq!(d.odtlacok_servera(&k), "");
        let (b, _) = d.odpoved_krabicke(&k, true, &Sprava::nova().s(kd::POLE_ODTLACKU, ""));
        assert!(b.is_empty(), "PC ešte nič neposlalo – bez zmeny");
        let mut balik = kd::Balik::default();
        balik.s3.text = Some("meno=Moja aplikácia".into());
        let (o, ulozene) = d.prijmi_od_pc(&k, &balik.do_bajtov()).unwrap();
        assert_eq!(o, balik.odtlacok());
        assert!(ulozene.is_some());
        assert!(d.prijmi_od_pc(&k, &balik.do_bajtov()).unwrap().1.is_none(), "rovnaký sa neukladá znova");
        assert!(d.prijmi_od_pc(&k, b"XXXX").is_err());
        let restart = Domov::default();
        assert_eq!(restart.odtlacok_servera(&k), balik.odtlacok());
        // uložené len mimo zrkadleného stromu
        assert!(crate::synchronizacia::zoznam(&k).is_empty());
    }

    /// Skúšobný server v pamäti (rovnaké spracovanie ako sieť – `siet::obsluz`).
    struct Pamatovy<'a> {
        koren: &'a Path,
        domov: &'a Domov,
        stary: bool,
    }

    impl crate::synchronizacia::Server for Pamatovy<'_> {
        fn bajty(&mut self, _: &Sprava) -> Result<Vec<u8>, String> {
            Err("nepoužité".into())
        }
        fn text(&mut self, s: &Sprava) -> Result<String, String> {
            if self.stary {
                return Ok(format!("chyba neznáma žiadosť {}", s.pole("ziadost").unwrap_or("")));
            }
            match s.pole("ziadost") {
                Some(kd::ZIADOST_ODTLACOK) => {
                    Ok(format!("ok odtlacok={}", self.domov.odtlacok_servera(self.koren)))
                }
                Some(kd::ZIADOST_NASTAV) => self
                    .domov
                    .prijmi_od_pc(self.koren, &s.obsah)
                    .map(|(o, _)| format!("ok odtlacok={o}"))
                    .or_else(|e| Ok(format!("chyba {e}"))),
                _ => Err("neznáma".into()),
            }
        }
    }

    #[test]
    fn pc_posle_serveru_len_zmenu_a_na_pc_nic_nepribudne() {
        let (pc, sv) = (docasny("pc2"), docasny("sv2"));
        let s3 = pc.join("_domov").join("S3");
        fs::create_dir_all(pc.join("_domov").join("_ikony-na-vyber")).unwrap();
        fs::write(pc.join("_domov").join("_ikony-na-vyber").join("x.png"), png(5, 5)).unwrap();
        fs::create_dir_all(&s3).unwrap();
        fs::write(s3.join("APLIKACIA.TXT"), "meno=Kino\r\n").unwrap();
        let pred = subory(&pc);
        let (dpc, dsv) = (Domov::default(), Domov::default());
        let mut server = Pamatovy { koren: &sv, domov: &dsv, stary: false };
        let a = dpc.posli_serveru(&mut server, &pc).unwrap().expect("prvý raz odovzdané");
        assert_eq!(dsv.odtlacok_servera(&sv), a.odtlacok);
        assert!(dpc.posli_serveru(&mut server, &pc).unwrap().is_none(), "bez zmeny nič");
        // vlastník vyprázdni _domov → „nič“ ide tiež
        fs::remove_file(s3.join("APLIKACIA.TXT")).unwrap();
        let nic = dpc.posli_serveru(&mut server, &pc).unwrap().unwrap();
        assert_eq!(nic.odtlacok, kd::Balik::default().odtlacok());
        // starý server: chyba, nič sa nezmení
        let mut stary = Pamatovy { koren: &sv, domov: &dsv, stary: true };
        assert!(dpc.posli_serveru(&mut stary, &pc).unwrap_err().contains("staršia verzia"));
        // na PC zberač nič nevytvoril (zmenu urobil len „vlastník“)
        let mut po = pred.clone();
        po.retain(|(c, _)| !c.ends_with("APLIKACIA.TXT"));
        assert_eq!(subory(&pc), po);
    }
}

//! **H206 – pravidlá tematických zoznamov S3, strana zberača** (samostatná cesta vedľa balíka `_domov` – rozhodnutie
//! A po kontrole H210 D1; zápis, žiadosti a sloty v KORENIACH [`sklenik_korene::tematicke`]).
//!
//! - **PC:** súbor `MERANIA\_domov\TEMATICKE-ZOZNAMY.TXT` sa číta len pri zmene podpisu (veľkosť, čas zmeny). Pri
//!   každej synchronizácii (raz za minútu) sa PC opýta servera na odtlačok ([`kt::ZIADOST_ODTLACOK`]) a pri rozdiele
//!   pošle pravidlá ([`kt::ZIADOST_NASTAV`]). Súbor, ktorý sa odmietne (nad 16 KiB, nie UTF-8), PC ohlási raz do
//!   okna ([`Tematicke::nove_odmietnutie`]) a krabičky dostanú „súbor nie je“ (zabudované pravidlá).
//! - **Starý server** žiadosti nepozná („chyba neznáma žiadosť“): PC to ohlási raz a ďalší pokus urobí až o
//!   [`ZNOVA_PO_STAROM_SERVERI`] – žiadne nahrávanie ani riadok každú minútu (H167 K1).
//! - **Server** uloží posledné pravidlá do slotov `tematicke-1|2` v priečinku balíka `_domov` mimo zrkadleného stromu
//!   ([`crate::domov::ULOZENY`]); po reštarte ich číta zo slotu. Krabičke dá celý zápis len pri inom odtlačku.
//!
//! **Súkromie:** do okna a denníka len veľkosť súboru a odtlačok 8 znakov – nikdy mená zoznamov.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sklenik_korene::domov::{kratky, odpoved_krabicke, odtlacok_z_odpovede};
use sklenik_korene::tematicke as kt;
use sklenik_korene::zber::Sprava;

/// Po odpovedi starého servera („neznáma žiadosť“) sa PC znova pýta až o hodinu.
pub const ZNOVA_PO_STAROM_SERVERI: Duration = Duration::from_secs(3600);

/// Pravidlá, ktoré zberač práve dáva: zápis, odtlačok, popis bez obsahu.
#[derive(Clone)]
pub struct Aktualne {
    pub zapis: Arc<Vec<u8>>,
    pub odtlacok: String,
    pub popis: String,
}

impl std::fmt::Debug for Aktualne {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Aktualne({}, {})", kratky(&self.odtlacok), self.popis)
    }
}

impl Aktualne {
    fn z_pravidiel(p: &kt::Pravidla) -> Aktualne {
        let zapis = p.do_bajtov();
        Aktualne {
            odtlacok: sklenik_korene::domov::odtlacok(&zapis),
            zapis: Arc::new(zapis),
            popis: p.popis(),
        }
    }
}

#[derive(Debug, Default)]
struct Pamat {
    /// PC: podpis súboru, z ktorého sú `aktualne` (`Some(None)` = súbor nie je)
    podpis: Option<Option<(String, u64, u128)>>,
    aktualne: Option<Aktualne>,
    /// PC: dôvod odmietnutia súboru a či už bol ohlásený
    odmietnute: Option<&'static str>,
    ohlasene: Option<&'static str>,
    /// server: slot už prečítaný
    nacitane: bool,
    /// PC: starý server – ďalší pokus až po tomto čase
    stary_server_do: Option<Instant>,
}

/// Vyrovnávacia pamäť pravidiel zberača (PC: zo súboru, server: zo slotu).
#[derive(Debug, Default)]
pub struct Tematicke {
    pamat: Mutex<Pamat>,
}

impl Tematicke {
    fn zamkni(&self) -> std::sync::MutexGuard<'_, Pamat> {
        self.pamat.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Pravidlá, ktoré zberač dáva. PC: vždy (aj „súbor nie je“), súbor sa číta len pri zmene podpisu. Server: posledné
    /// od PC zo slotu, `None` = PC ešte nič neposlalo.
    pub fn aktualne(&self, koren: &Path, server: bool) -> Option<Aktualne> {
        let mut p = self.zamkni();
        if server {
            if !p.nacitane {
                p.nacitane = true;
                p.aktualne = kt::citaj_slot(&koren.join(crate::domov::ULOZENY))
                    .map(|(x, _)| Aktualne::z_pravidiel(&x));
            }
        } else {
            let podpis = kt::podpis(koren);
            if p.podpis.as_ref() != Some(&podpis) || p.aktualne.is_none() {
                let z = kt::zo_priecinka(koren);
                p.aktualne = Some(Aktualne::z_pravidiel(&z.pravidla));
                p.odmietnute = z.odmietnute;
                p.podpis = Some(podpis);
            }
        }
        p.aktualne.clone()
    }

    /// **PC (H210 d2):** súbor pravidiel bol odmietnutý a ešte sa to neohlásilo → riadok do okna (raz pri zmene).
    pub fn nove_odmietnutie(&self, koren: &Path) -> Option<String> {
        let _ = self.aktualne(koren, false);
        let mut p = self.zamkni();
        if p.odmietnute == p.ohlasene {
            return None;
        }
        p.ohlasene = p.odmietnute;
        p.odmietnute.map(|e| {
            format!(
                "tematické zoznamy: _domov\\{} odmietnutý – {e}; krabičky použijú zabudované pravidlá",
                kt::SUBOR
            )
        })
    }

    /// Odpoveď na [`kt::ZIADOST`] krabičky: bajty (prázdne = bez zmeny) a `Some(aktualne)`, keď išli celé pravidlá.
    pub fn odpoved_krabicke(&self, koren: &Path, server: bool, s: &Sprava) -> (Vec<u8>, Option<Aktualne>) {
        let ma = s.pole(kt::POLE_ODTLACKU).unwrap_or("").trim();
        let a = self.aktualne(koren, server);
        let d = odpoved_krabicke(a.as_ref().map(|a| (a.zapis.as_slice(), a.odtlacok.as_str())), ma);
        let poslane = (!d.is_empty()).then_some(a).flatten();
        (d, poslane)
    }

    /// Server: odtlačok posledných pravidiel od PC (prázdny = nič).
    pub fn odtlacok_servera(&self, koren: &Path) -> String {
        self.aktualne(koren, true).map(|a| a.odtlacok).unwrap_or_default()
    }

    /// Server: pravidlá od PC ([`kt::ZIADOST_NASTAV`]) – overí ich, pri zmene uloží do slotu. Vráti (odtlačok na
    /// serveri, `Some(aktualne)` keď sa uložili). Chyba je pevný text bez obsahu.
    pub fn prijmi_od_pc(&self, koren: &Path, obsah: &[u8]) -> Result<(String, Option<Aktualne>), String> {
        let p = kt::Pravidla::z_bajtov(obsah).map_err(|e| format!("tematické zoznamy odmietnuté – {e}"))?;
        let nove = Aktualne::z_pravidiel(&p);
        if self.aktualne(koren, true).is_some_and(|a| a.odtlacok == nove.odtlacok) {
            return Ok((nove.odtlacok, None));
        }
        kt::uloz_slot(&koren.join(crate::domov::ULOZENY), &p)
            .map_err(|e| format!("tematické zoznamy sa nedajú uložiť ({})", e.kind()))?;
        let mut m = self.zamkni();
        m.aktualne = Some(nove.clone());
        m.nacitane = true;
        Ok((nove.odtlacok.clone(), Some(nove)))
    }

    /// **PC → server** pri synchronizácii: pri inom odtlačku na serveri pošle pravidlá (aj „súbor nie je“). Vráti
    /// `Some(aktualne)`, keď sa odovzdali. Starý server žiadosť nepozná → chyba (do okna raz) a ďalší pokus až o
    /// [`ZNOVA_PO_STAROM_SERVERI`] (dovtedy `Ok(None)` bez žiadosti).
    pub fn posli_serveru<S: crate::synchronizacia::Server>(
        &self,
        sv: &mut S,
        koren: &Path,
    ) -> Result<Option<Aktualne>, String> {
        self.posli_serveru_v(sv, koren, Instant::now())
    }

    fn posli_serveru_v<S: crate::synchronizacia::Server>(
        &self,
        sv: &mut S,
        koren: &Path,
        teraz: Instant,
    ) -> Result<Option<Aktualne>, String> {
        if self.zamkni().stary_server_do.is_some_and(|t| teraz < t) {
            return Ok(None);
        }
        let Some(a) = self.aktualne(koren, false) else { return Ok(None) };
        let t = sv.text(&Sprava::nova().s("ziadost", kt::ZIADOST_ODTLACOK))?;
        let Some(na_serveri) = odtlacok_z_odpovede(&t) else {
            self.zamkni().stary_server_do = Some(teraz + ZNOVA_PO_STAROM_SERVERI);
            return Err(
                "server zberača ešte nepozná tematické zoznamy (staršia verzia) – ďalší pokus o hodinu"
                    .into(),
            );
        };
        self.zamkni().stary_server_do = None;
        if na_serveri == a.odtlacok {
            return Ok(None);
        }
        let r = sv.text(&Sprava::nova().s("ziadost", kt::ZIADOST_NASTAV).s_obsahom(a.zapis.to_vec()))?;
        match odtlacok_z_odpovede(&r) {
            Some(o) if o == a.odtlacok => Ok(Some(a)),
            Some(_) => Err("server zberača tematické zoznamy neprijal (iný odtlačok)".into()),
            None => Err("server zberača tematické zoznamy odmietol".into()),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::fs;

    fn docasny(meno: &str) -> std::path::PathBuf {
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("orchidea-zberac-tematicke-{meno}-{n}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Skúšobný server v pamäti; `stary` = zberač pred H206 (žiadosti nepozná). Počíta žiadosti.
    struct Pamatovy<'a> {
        koren: &'a Path,
        t: &'a Tematicke,
        stary: bool,
        ziadosti: usize,
        nahrate: usize,
    }

    impl crate::synchronizacia::Server for Pamatovy<'_> {
        fn bajty(&mut self, _: &Sprava) -> Result<Vec<u8>, String> {
            Err("nepoužité".into())
        }
        fn text(&mut self, s: &Sprava) -> Result<String, String> {
            self.ziadosti += 1;
            if self.stary {
                return Ok(format!("chyba neznáma žiadosť {}", s.pole("ziadost").unwrap_or("")));
            }
            match s.pole("ziadost") {
                Some(kt::ZIADOST_ODTLACOK) => {
                    Ok(format!("ok odtlacok={}", self.t.odtlacok_servera(self.koren)))
                }
                Some(kt::ZIADOST_NASTAV) => {
                    self.nahrate += 1;
                    self.t
                        .prijmi_od_pc(self.koren, &s.obsah)
                        .map(|(o, _)| format!("ok odtlacok={o}"))
                        .or_else(|e| Ok(format!("chyba {e}")))
                }
                _ => Err("neznáma".into()),
            }
        }
    }

    /// Nový PC × nový server: len zmena, aj „súbor nie je“; server po reštarte dáva posledné; krabička len pri inom
    /// odtlačku; balík `_domov` sa nemení; na PC nič nepribudne; uložené mimo zrkadleného stromu.
    #[test]
    fn h206_pc_server_krabicka() {
        let (pc, sv) = (docasny("pc"), docasny("sv"));
        let d = pc.join("_domov");
        fs::create_dir_all(d.join("S3")).unwrap();
        fs::write(d.join("S3").join("APLIKACIA.TXT"), "meno=Kino\r\n").unwrap();
        let balik = sklenik_korene::domov::zo_priecinka(&pc).balik.do_bajtov();
        fs::write(d.join("TEMATICKE-ZOZNAMY.TXT"), "ZIMA | Zima | 1.12.–jar-1\r\n").unwrap();
        let (tpc, tsv) = (Tematicke::default(), Tematicke::default());
        // server bez pravidiel od PC: krabička „bez zmeny“
        let (b, _) = tsv.odpoved_krabicke(&sv, true, &Sprava::nova().s(kt::POLE_ODTLACKU, ""));
        assert!(b.is_empty());
        let mut server = Pamatovy { koren: &sv, t: &tsv, stary: false, ziadosti: 0, nahrate: 0 };
        let a = tpc.posli_serveru(&mut server, &pc).unwrap().expect("prvý raz odovzdané");
        assert_eq!(a.popis, "súbor 29 B");
        assert!(tpc.posli_serveru(&mut server, &pc).unwrap().is_none(), "bez zmeny nič");
        assert_eq!(server.nahrate, 1);
        // krabička: celé pravidlá raz, potom bez zmeny
        let (b, poslane) = tsv.odpoved_krabicke(&sv, true, &Sprava::nova().s(kt::POLE_ODTLACKU, ""));
        assert_eq!(b, *a.zapis);
        assert!(poslane.is_some());
        let (b, _) = tsv.odpoved_krabicke(&sv, true, &Sprava::nova().s(kt::POLE_ODTLACKU, &a.odtlacok));
        assert!(b.is_empty());
        // A11 – server nebeží, krabičke odpovedá PC priamo zo súboru
        let (b, _) = tpc.odpoved_krabicke(&pc, false, &Sprava::nova().s(kt::POLE_ODTLACKU, ""));
        assert_eq!(b, *a.zapis);
        // reštart servera: zo slotu
        assert_eq!(Tematicke::default().odtlacok_servera(&sv), a.odtlacok);
        assert!(crate::synchronizacia::zoznam(&sv).is_empty(), "mimo zrkadleného stromu");
        // vlastník súbor zmaže → „súbor nie je“ ide tiež
        fs::remove_file(d.join("TEMATICKE-ZOZNAMY.TXT")).unwrap();
        let nic = tpc.posli_serveru(&mut server, &pc).unwrap().unwrap();
        assert_eq!(nic.odtlacok, kt::Pravidla::default().odtlacok());
        // balík _domov bez zmeny (bajt po bajte)
        assert_eq!(sklenik_korene::domov::zo_priecinka(&pc).balik.do_bajtov(), balik);
        assert!(tsv.prijmi_od_pc(&sv, b"XXXX").is_err());
    }

    /// Nový PC × starý server: chyba raz, ďalší pokus až o hodinu – žiadne nahrávanie ani žiadosť každú minútu.
    #[test]
    fn h206_stary_server_raz_za_hodinu() {
        let (pc, sv) = (docasny("pc-stary"), docasny("sv-stary"));
        fs::create_dir_all(pc.join("_domov")).unwrap();
        fs::write(pc.join("_domov").join("TEMATICKE-ZOZNAMY.TXT"), "ZIMA | Zima | 1.12.–jar-1\r\n").unwrap();
        let (tpc, tsv) = (Tematicke::default(), Tematicke::default());
        let mut stary = Pamatovy { koren: &sv, t: &tsv, stary: true, ziadosti: 0, nahrate: 0 };
        let t0 = Instant::now();
        let e = tpc.posli_serveru_v(&mut stary, &pc, t0).unwrap_err();
        assert!(e.contains("staršia verzia"), "{e}");
        for m in 1..60 {
            let t = t0 + Duration::from_secs(60 * m);
            assert!(tpc.posli_serveru_v(&mut stary, &pc, t).unwrap().is_none(), "minúta {m}");
        }
        assert_eq!((stary.ziadosti, stary.nahrate), (1, 0), "jediná žiadosť za hodinu");
        assert!(tpc.posli_serveru_v(&mut stary, &pc, t0 + ZNOVA_PO_STAROM_SERVERI).is_err());
        assert_eq!(stary.ziadosti, 2);
        // server sa aktualizoval → odovzdá sa po uplynutí hodiny
        let mut novy = Pamatovy { koren: &sv, t: &tsv, stary: false, ziadosti: 0, nahrate: 0 };
        let t2 = t0 + ZNOVA_PO_STAROM_SERVERI * 2;
        assert!(tpc.posli_serveru_v(&mut novy, &pc, t2).unwrap().is_some());
    }

    /// H210 d2: odmietnutý súbor (nie UTF-8) – riadok do okna raz, krabičky „súbor nie je“; oprava – nič.
    #[test]
    fn h206_odmietnuty_subor_ohlasi_raz() {
        let pc = docasny("pc-zle");
        fs::create_dir_all(pc.join("_domov")).unwrap();
        let t = Tematicke::default();
        assert_eq!(t.nove_odmietnutie(&pc), None);
        fs::write(pc.join("_domov").join("tematicke-zoznamy.txt"), [0xffu8, 0xfe, b'Z', 0]).unwrap();
        let r = t.nove_odmietnutie(&pc).unwrap();
        assert!(r.contains("UTF-8") && r.contains("TEMATICKE-ZOZNAMY.TXT"), "{r}");
        assert_eq!(t.nove_odmietnutie(&pc), None, "raz");
        assert_eq!(t.aktualne(&pc, false).unwrap().odtlacok, kt::Pravidla::default().odtlacok());
        fs::write(pc.join("_domov").join("tematicke-zoznamy.txt"), "ZIMA | Zima | 1.12.–jar-1 ").unwrap();
        assert_eq!(t.nove_odmietnutie(&pc), None);
        assert!(t.aktualne(&pc, false).unwrap().popis.starts_with("súbor "));
    }
}

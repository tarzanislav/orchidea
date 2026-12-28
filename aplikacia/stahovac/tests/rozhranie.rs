//! Konzolové rozhranie ako čistá logika nad vymysleným vstupom a výstupom: výber relácie → správny plán
//! archívu, film, celá séria postupne, prerušenie a pokračovanie, prvé spustenie (heslo nikde vo výpise),
//! denník len so štruktúrou.

mod skusobny;

use lyra_stiahnutie::{
    ChybaStiahnutia, DruhChyby, DruhStiahnutia, Hotove, PlanStiahnutia, StavStopy, Udalost, VolbyStahovania,
    ZaznamStopy, Zhrnutie,
};
use orchidea_media::DruhStopy;
use orchidea_stahovac::katalog::Katalog;
use orchidea_stahovac::nastavenia::Nastavenia;
use orchidea_stahovac::rozhranie::{Aplikacia, Koniec, Konzola, Vykonavac, zadaj_ucet};
use orchidea_stahovac::ucet::Ucet;
use skusobny::{HESLO, MENO, Server, T, den, sluzba};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// Konzola so vstupom vopred a zapísaným výstupom.
struct Skusobna {
    vstup: VecDeque<String>,
    vystup: String,
}

impl Skusobna {
    fn nova(vstup: &[&str]) -> Skusobna {
        Skusobna { vstup: vstup.iter().map(|s| s.to_string()).collect(), vystup: String::new() }
    }
}

impl Konzola for Skusobna {
    fn citaj(&mut self) -> Option<String> {
        self.vstup.pop_front()
    }
    fn citaj_tajne(&mut self) -> Option<String> {
        self.vstup.pop_front()
    }
    fn pis(&mut self, t: &str) {
        self.vystup.push_str(t);
        self.vystup.push('\n');
    }
    fn pokrok(&mut self, t: &str) {
        self.vystup.push_str(t);
        self.vystup.push('\r');
    }
}

/// Vykonávač, ktorý si plány len zapíše; `prerusit` = vrátiť zrušenie.
struct Zapisovac {
    plany: Vec<(PlanStiahnutia, PathBuf)>,
    prerusit: bool,
}

fn zhrnutie(plan: &PlanStiahnutia, stav: &'static str) -> Zhrnutie {
    Zhrnutie {
        druh: plan.druh,
        forma: plan.kandidati[0].forma,
        stav,
        bajtov: 1234,
        ms: 10,
        stop_zvuku: 2,
        stop_titulkov: 1,
        preskocenych: 1,
        posun_pdt: None,
        vystup_mb: 0,
        trvanie_s: 0,
    }
}

impl Vykonavac for Zapisovac {
    fn stiahni(
        &mut self,
        plan: &PlanStiahnutia,
        priecinok: &Path,
        _volby: &VolbyStahovania,
        udalost: &mut dyn FnMut(&Udalost),
    ) -> Result<Hotove, ChybaStiahnutia> {
        self.plany.push((plan.clone(), priecinok.to_path_buf()));
        udalost(&Udalost::Pokrok {
            bajtov: 1 << 20,
            celkom: Some(4 << 20),
            segment: 0,
            segmentov: None,
            rychlost_bps: 8 << 20,
        });
        if self.prerusit {
            return Err(ChybaStiahnutia {
                druh: DruhChyby::Zrusene,
                dovod: "zrušené".into(),
                zhrnutie: zhrnutie(plan, "zrusene"),
            });
        }
        let stopa = |druh, jazyk: &str, stav| ZaznamStopy {
            pid: 256,
            druh,
            kodek: "AAC".into(),
            jazyk: Some(jazyk.into()),
            stav,
        };
        Ok(Hotove {
            subor: priecinok.join(&plan.meno_suboru),
            trvanie_ms: 3_600_000,
            stopy: vec![
                stopa(DruhStopy::Zvuk, "slk", StavStopy::Zapisana { cislo: 2 }),
                stopa(DruhStopy::Zvuk, "eng", StavStopy::Zapisana { cislo: 3 }),
                stopa(DruhStopy::Titulky, "slk", StavStopy::Zapisana { cislo: 4 }),
                stopa(DruhStopy::Zvuk, "ces", StavStopy::Preskocena("nepodporený kodek".into())),
            ],
            zhrnutie: zhrnutie(plan, "hotovo"),
        })
    }
}

fn hodiny() -> i64 {
    T
}

struct Prostredie {
    server: Server,
    priecinok: PathBuf,
}

impl Prostredie {
    fn nove(meno: &str) -> Prostredie {
        let priecinok =
            std::env::temp_dir().join(format!("orchidea-stahovac-ui-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&priecinok);
        Prostredie { server: Server::spusti(sluzba), priecinok }
    }

    /// Spustí hlavnú ponuku so vstupom; vráti výstup a plány.
    fn spusti(&self, vstup: &[&str], prerusit: bool) -> (String, Vec<(PlanStiahnutia, PathBuf)>, Koniec) {
        let u = Ucet::novy(&self.server.adresa(), MENO, HESLO).unwrap();
        let mut k = Skusobna::nova(vstup);
        let mut v = Zapisovac { plany: Vec::new(), prerusit };
        let mut katalog = Katalog::novy(&u, &self.priecinok.join("pamat"));
        katalog.hodiny = hodiny;
        let nastavenia = Nastavenia { priecinok: self.priecinok.join("Videos"), ..Nastavenia::default() };
        let mut app = Aplikacia {
            k: &mut k,
            vyk: &mut v,
            katalog,
            nastavenia,
            priecinok: self.priecinok.clone(),
            hodiny,
            pasmo_min: 60,
            posun_servera_min: 60,
        };
        let koniec = app.hlavna_ponuka();
        assert!(k.vstup.is_empty(), "nevyužitý vstup: {:?}\n{}", k.vstup, k.vystup);
        (k.vystup, v.plany, koniec)
    }

    fn dennik(&self) -> String {
        std::fs::read_to_string(self.priecinok.join("dennik.txt")).unwrap_or_default()
    }
}

impl Drop for Prostredie {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.priecinok);
    }
}

#[test]
fn archiv_vyber_relacie_dava_spravny_plan() {
    let p = Prostredie::nove("archiv");
    // 3 Archív → stanica 1 → deň 2 (včera) → relácia 1 → 1 Stiahnuť → späť až po koniec
    let (vystup, plany, koniec) = p.spusti(&["3", "1", "2", "1", "1", "0", "0", "0", "0"], false);
    assert_eq!(koniec, Koniec::Koniec);
    assert_eq!(plany.len(), 1, "{vystup}");
    let (plan, priecinok) = &plany[0];
    let zaciatok = den(2026, 12, 25) + 19 * 3600;
    assert_eq!(plan.druh, DruhStiahnutia::Archiv);
    assert_eq!(plan.kluc, format!("archiv:42:{zaciatok}"));
    assert_eq!(plan.nazov, "Večerná relácia");
    assert_eq!(plan.meno_suboru, "Večerná relácia 2026-12-25 20-00.mkv", "miestny čas v mene");
    let o = plan.okno.unwrap();
    assert_eq!(o.zaciatok, zaciatok - 300, "predstih 5 min");
    assert_eq!(o.koniec, zaciatok + 3600 + 600, "presah 10 min");
    assert_eq!(o.start, o.zaciatok + 3600, "čas servera +60 min");
    assert_eq!(plan.kandidati.len(), 3);
    assert!(plan.kandidati[0].adresa.odkaz().contains("/timeshift/"));
    assert!(plan.orezanie.is_some());
    assert!(priecinok.ends_with("Videos"));
    // výpis: relácie v miestnom čase, pokrok, hotový súbor so stopami
    assert!(vystup.contains("20:00–21:00  Večerná relácia"), "{vystup}");
    assert!(vystup.contains("včera (piatok 25. 12.)"), "{vystup}");
    assert!(vystup.contains(" 25 %  1,0 MB z 4,0 MB"));
    assert!(vystup.contains("Hotovo! Súbor je uložený:"));
    assert!(vystup.contains("Zvuk: slk, eng"));
    assert!(vystup.contains("Titulky: slk"));
    assert!(vystup.contains("Preskočená stopa: zvuk (AAC, ces) – nepodporený kodek"));
    assert!(!vystup.contains(HESLO) && !vystup.contains(MENO), "výpis bez prihlasovacích údajov");
    // denník: len štruktúra
    let d = p.dennik();
    assert!(d.contains("STIAHNUTIE druh=archiv forma=ts stav=hotovo bajtov=1234"), "{d}");
    assert!(!d.contains("Večerná") && !d.contains(HESLO));
    // po úspechu nič nie je rozpracované
    assert!(orchidea_stahovac::rozpracovane::nacitaj(&p.priecinok).is_empty());
}

#[test]
fn dnesna_relacia_podrobnosti_a_spat() {
    let p = Prostredie::nove("bezi");
    // dnes: ranná relácia 10:00–11:00 skončila (teraz 16:46) → podrobnosti s menom súboru, potom 0 = späť
    let (vystup, plany, _) = p.spusti(&["3", "1", "1", "1", "0", "0", "0", "0", "0"], false);
    assert!(plany.is_empty());
    assert!(vystup.contains("Ranná relácia"));
    assert!(vystup.contains("Uloží sa ako: Ranná relácia 2026-12-26 10-00.mkv"), "{vystup}");
}

#[test]
fn film_a_cela_seria() {
    let p = Prostredie::nove("film");
    // 1 Filmy → kategória 1 → film 1 → Stiahnuť → späť; 2 Seriály → kat. 1 → seriál 1 → séria 1 → V → Áno
    let vstup = ["1", "1", "1", "1", "0", "0", "2", "1", "1", "1", "V", "1", "0", "0", "0", "0", "0"];
    let (vystup, plany, _) = p.spusti(&vstup, false);
    let kluce: Vec<&str> = plany.iter().map(|(p, _)| p.kluc.as_str()).collect();
    assert_eq!(kluce, ["vod:film:501", "vod:diel:9001", "vod:diel:9002"], "{vystup}");
    assert_eq!(plany[0].0.meno_suboru, "Prvý film (2001).mkv");
    assert!(vystup.contains("Jazyky zvuku podľa servera: slo"));
    assert!(vystup.contains("Dĺžka: 1 h 30 min"));
    assert_eq!(plany[1].0.meno_suboru, "Skúšobný seriál S01E01 Pilot.mkv");
    assert!(vystup.contains("Sťahujem (2/2): Skúšobný seriál S01E02 Druhý"));
    assert!(vystup.contains("Séria: stiahnutých 2 z 2 dielov"));
    assert_eq!(p.dennik().lines().count(), 3);
}

#[test]
fn prerusenie_a_pokracovanie() {
    let p = Prostredie::nove("pokracovanie");
    let (vystup, plany, _) = p.spusti(&["1", "1", "2", "1", "0", "0", "0"], true);
    assert!(vystup.contains("Sťahovanie je prerušené"), "{vystup}");
    let r = orchidea_stahovac::rozpracovane::nacitaj(&p.priecinok);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].kluc(), "vod:film:502");
    // 5 Rozpracované → 1 → Pokračovať → späť → koniec: rovnaký plán (rovnaký kontrolný súčet)
    let (vystup2, plany2, _) = p.spusti(&["5", "1", "1", "0"], false);
    assert_eq!(plany2.len(), 1, "{vystup2}");
    assert_eq!(plany2[0].0.kontrolny_sucet(), plany[0].0.kontrolny_sucet());
    assert!(vystup2.contains("film: Druhý film"));
    assert!(vystup2.contains("Nemáš žiadne rozpracované sťahovania."));
    let t = std::fs::read_to_string(p.priecinok.join("rozpracovane.txt")).unwrap();
    assert!(!t.contains(HESLO));
}

#[test]
fn filter_a_strany() {
    let p = Prostredie::nove("filter");
    // 1 Filmy → kategória 1 → filter „druh“ → položka 1 = Druhý film → späť ×3 → koniec
    let (vystup, _, _) = p.spusti(&["1", "1", "druh", "1", "0", "0", "0", "0"], false);
    assert!(vystup.contains("Hľadám „druh“ – nájdené: 1"), "{vystup}");
    assert!(vystup.contains("Film: Druhý film"));
}

#[test]
fn hladanie_a_nastavenia() {
    let p = Prostredie::nove("hladanie");
    let vstup = ["4", "serial", "1", "0", "0", "6", "2", "7", "4", "slk, eng", "6"];
    let (vystup, _, koniec) = p.spusti(&vstup, false);
    assert!(vystup.contains("seriál: Skúšobný seriál (2020)"), "{vystup}");
    assert_eq!(koniec, Koniec::ZmenaUctu);
    let n = Nastavenia::nacitaj(&p.priecinok);
    assert_eq!((n.predstih_min, n.jazyky.clone()), (7, vec!["slk".to_string(), "eng".to_string()]));
}

#[test]
fn prve_spustenie_bez_hesla_vo_vypise() {
    let s = Server::spusti(sluzba);
    let d = std::env::temp_dir().join(format!("orchidea-stahovac-prve-{}", std::process::id()));
    let mut k = Skusobna::nova(&[&s.adresa(), MENO, "zle", &s.adresa(), MENO, HESLO]);
    let mut over = |u: &Ucet| Katalog::novy(u, &d).over_ucet();
    let (u, st) = zadaj_ucet(&mut k, &mut over, 60).unwrap();
    assert_eq!(u.prihlasenie().heslo, HESLO);
    assert_eq!(st.posun_servera_min, Some(60));
    assert!(k.vystup.contains("Server odmietol prihlásenie"));
    assert!(k.vystup.contains("Účet je aktívny do 31. 12. 2027."), "{}", k.vystup);
    assert!(!k.vystup.contains(HESLO) && !k.vystup.contains("zle\n"), "heslo sa nevypíše");
    assert!(!k.vystup.contains("spojen"), "počet spojení sa nevypisuje");
    let _ = std::fs::remove_dir_all(&d);
}

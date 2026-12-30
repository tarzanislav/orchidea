//! **H488 – robot na meranie proti skutočným obrazovkám** (30. 12. 2026): ten istý Domov a tá istá relácia Kinovne ako
//! na krabičke, v oboch rozloženiach Domova. Vymyslené sú len odpovede servera a film. Model v `skusky.rs` si správanie
//! Domova iba predstavoval, preto neodhalil, že kláves Domov ide pri väčšom písme na Počasie.

use super::*;
use crate::hyfa::Vystup;
use crate::s3::{
    KrokS3, PrikazS3, RelaciaS3, SpravaS3, UlozenyDomov, VysledokS3, ZdrojDomova, robot_obrazovka,
};
use orchidea_tv::s3::{UdalostDetailuS3, UdalostDomovaS3, UdalostKniznice};
use orchidea_tv::{Akcia, Domov, PocasieDomova, PrvokDomova};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use std::collections::BTreeMap;

const DEN: i64 = 20_448;

fn titul(id: &str) -> String {
    let druh = if id.starts_with('s') { "series" } else { "movie" };
    format!(
        r#"{{"id":"{id}","kind":"{druh}","title":"T {id}","runtime_minutes":96,"images":{{"poster":"/i/{id}"}}}}"#
    )
}

/// Domov Kinovne s radmi KLÍČa ako na krabičke (Novo pridané filmy je štvrtý rad).
fn domov_kinovne() -> lyra_s3::Domov {
    let rady = [
        ("orchidea:pokracovat", 0, 3),
        ("orchidea:dalsia-epizoda", 3, 5),
        ("orchidea:chcem-vidiet", 5, 9),
        ("orchidea:novo-filmy", 9, 29),
        ("orchidea:novo-serialy", 29, 40),
    ];
    let bloky: Vec<_> = rady
        .iter()
        .map(|&(id, a, b)| {
            let idy: Vec<_> = (a..b).map(|i| format!(r#""m{i}""#)).collect();
            format!(r#"{{"id":"{id}","type":"row","item_ids":[{}]}}"#, idy.join(","))
        })
        .collect();
    let polozky: Vec<_> = (0..40).map(|i| format!(r#""m{i}":{}"#, titul(&format!("m{i}")))).collect();
    let t = format!(r#"{{"blocks":[{}],"items":{{{}}}}}"#, bloky.join(","), polozky.join(","));
    lyra_s3::typy::rozober_domov(t.as_bytes()).expect("domov")
}

/// Krabička: proces TV (Domov a Kinovňa) a ponuka vypnutia KLÍČa.
struct Krabicka {
    domov: Domov,
    stupnica: StupnicaTv,
    s3: Option<RelaciaS3>,
    film: bool,
    pohotovost: bool,
    ponuka: Option<u8>,
    /// požiadavky, ktoré by išli na server, podľa druhu
    poziadavky: BTreeMap<&'static str, u32>,
}

impl Krabicka {
    fn nova(stupnica: StupnicaTv) -> Krabicka {
        let mut domov = Domov::so_stupnicou(crate::tv_obrazovka::udaje(PocasieDomova::Bez), stupnica);
        domov.zamer(PrvokDomova::Aplikacia(Aplikacia::MedialnyServer));
        Krabicka {
            domov,
            stupnica,
            s3: None,
            film: false,
            pohotovost: false,
            ponuka: None,
            poziadavky: BTreeMap::new(),
        }
    }

    fn rataj(&mut self, co: &'static str) {
        *self.poziadavky.entry(co).or_default() += 1;
    }

    /// Čo by na príkaz relácie odpovedalo vlákno so serverom.
    fn odpoved(&mut self, p: PrikazS3) -> Vec<SpravaS3> {
        let strana = |ids: Vec<String>| {
            let v: Vec<_> = ids.iter().map(|i| titul(i)).collect();
            Box::new(
                lyra_s3::typy::rozober_stranu(
                    format!(r#"{{"items":[{}],"next_cursor":null}}"#, v.join(",")).as_bytes(),
                )
                .expect("strana"),
            )
        };
        let detail =
            |id: &str| Box::new(lyra_s3::typy::rozober_detail(titul(id).as_bytes()).expect("detail"));
        match p {
            PrikazS3::Domov => {
                self.rataj("ine");
                vec![SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov_kinovne())))]
            }
            PrikazS3::Polozky(f) => {
                self.rataj(if f.hladaj.as_ref().is_some_and(|h| !h.is_empty()) {
                    "hladanie"
                } else {
                    "zoznam"
                });
                let c = if f.druh.as_deref() == Some("series") { 's' } else { 'f' };
                let s = strana((0..60).map(|i| format!("{c}{i}")).collect());
                vec![SpravaS3::Kniznica(UdalostKniznice::Strana(f, s))]
            }
            PrikazS3::PolozkyZoznamu { zoznam, filter } => {
                let s = strana((0..30).map(|i| format!("z{i}")).collect());
                vec![SpravaS3::TitulyZoznamu { zoznam, udalost: UdalostKniznice::Strana(filter, s) }]
            }
            PrikazS3::Polozka(id) => {
                self.rataj("detail");
                vec![SpravaS3::Detail(UdalostDetailuS3::Udaje(detail(&id)))]
            }
            PrikazS3::DetailVopred(id) => {
                self.rataj("detail");
                vec![SpravaS3::DetailVopred(detail(&id))]
            }
            PrikazS3::Deti(id) => {
                self.rataj("detail");
                vec![SpravaS3::Detail(UdalostDetailuS3::Deti(id, Vec::new()))]
            }
            PrikazS3::Zanre => {
                self.rataj("ine");
                vec![SpravaS3::Zanre((0..12).map(|i| format!("Žáner {i}")).collect())]
            }
            PrikazS3::NahodneNavrhy { filtre, .. } => vec![
                SpravaS3::Zaznam("S3: náhodný výber – druh=vsetko".into()),
                SpravaS3::NahodneNavrhy {
                    kluc: filtre.kluc_zasobnika(),
                    tituly: strana((0..5).map(|i| format!("n{i}")).collect()).polozky,
                    z_kolkych: 50,
                    opakuju_sa: false,
                },
            ],
            PrikazS3::Plan { .. } | PrikazS3::PlanSerialu { .. } => {
                self.rataj("prehravanie");
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// Ako `vykonaj_s3`: riadky do denníka, príkazy vláknu, zatvorenie.
    fn vykonaj(&mut self, v: VysledokS3, out: &mut Vec<String>) {
        let mut rad = vec![v];
        while let Some(v) = rad.pop() {
            for z in v.zaznam {
                out.push(format!("TV {z}"));
                if z.contains("žiadam plán") || z.contains("prehrať seriál") {
                    self.film = true;
                }
            }
            if v.krok == KrokS3::Zavriet {
                self.s3 = None;
                out.push("TV S3: zatvorené".into());
                self.domov.zamer(PrvokDomova::Aplikacia(Aplikacia::MedialnyServer));
            }
            for p in v.prikazy {
                for s in self.odpoved(p) {
                    if let Some(r) = self.s3.as_mut() {
                        rad.push(r.sprava(s));
                    }
                }
            }
        }
    }

    /// Ako na krabičke: domov z pamäte hneď (zameranie v ľavom menu, H224), stav a obnova zo servera potom.
    fn otvor_s3(&mut self, out: &mut Vec<String>) {
        let pamat = UlozenyDomov {
            domov: domov_kinovne(),
            obsah: 1,
            od: std::time::Instant::now(),
            zdroj: ZdrojDomova::Karta,
        };
        let (mut r, v) = RelaciaS3::nova_z_pamate(self.stupnica, 1.0, Some(pamat), None);
        robot_obrazovka::s_tematickymi(&mut r, orchidea_lokalizacia::kalendar::Den::novy(2026, 12, 30));
        self.s3 = Some(r);
        self.vykonaj(v, out);
        if let Some(r) = self.s3.as_mut() {
            let v = r.sprava(SpravaS3::Stav { server: true, sparovane: true });
            self.vykonaj(v, out);
        }
        out.push("TV S3: otvorenie z pamäte 12 ms (vlákno z pozadia 1 ms, relácia 1 ms, obraz 10 ms)".into());
    }

    fn klaves(&mut self, k: Kluc, out: &mut Vec<String>) {
        match k {
            Kluc::Prebud => self.pohotovost = false,
            _ if self.pohotovost => {}
            Kluc::Napajanie => self.ponuka = Some(0),
            _ if self.ponuka.is_some() => {
                if k == Kluc::Ok && self.ponuka.take() == Some(0) {
                    self.pohotovost = true;
                }
            }
            _ if self.film => {
                if matches!(k, Kluc::Stop | Kluc::Domov) {
                    self.film = false;
                    out.push("PREHRAVANIE 0".into());
                    if let Some(r) = self.s3.as_mut() {
                        let v = r.po_filme();
                        self.vykonaj(v, out);
                    }
                }
            }
            _ => self.klaves_tv(k, out),
        }
    }

    fn klaves_tv(&mut self, k: Kluc, out: &mut Vec<String>) {
        let t = match k {
            Kluc::Ok => orchidea_tv::Kluc::Ok,
            Kluc::Hore => orchidea_tv::Kluc::Hore,
            Kluc::Dole => orchidea_tv::Kluc::Dole,
            Kluc::Vlavo => orchidea_tv::Kluc::Vlavo,
            Kluc::Vpravo => orchidea_tv::Kluc::Vpravo,
            Kluc::Domov => orchidea_tv::Kluc::Domov,
            Kluc::Spat => orchidea_tv::Kluc::Spat,
            Kluc::Cislica(c) => orchidea_tv::Kluc::Cislica(c),
            _ => return,
        };
        if let Some(r) = self.s3.as_mut() {
            let v = r.kluc(t);
            self.vykonaj(v, out);
            if self.film {
                out.push("PREHRAVANIE 1".into());
            }
            return;
        }
        match crate::tv_obrazovka::kluc_domova_tv(&mut self.domov, t, true) {
            Akcia::Nic => {
                out.push(format!("TV Domov: kláves {t:?} na {:?} – bez pohybu (H70)", self.domov.zamerany()))
            }
            Akcia::Spusti(Aplikacia::MedialnyServer) => self.otvor_s3(out),
            _ => {}
        }
    }

    /// Klávesy jedného kroku, potom pokoj (náhľad v ľavom menu) a termíny (hľadanie, detail vopred).
    fn klavesy(&mut self, v: &[Kluc]) -> Vec<String> {
        let mut out = Vec::new();
        v.iter().for_each(|&k| self.klaves(k, &mut out));
        if !self.film
            && let Some(r) = self.s3.as_mut()
            && r.potrebny_pokoj().is_some()
        {
            let v = r.pokoj();
            self.vykonaj(v, &mut out);
        }
        if !self.film
            && let Some(r) = self.s3.as_mut()
        {
            let v = r.termin(std::time::Instant::now() + std::time::Duration::from_secs(5));
            self.vykonaj(v, &mut out);
        }
        out
    }

    fn obrazovka(&self) -> String {
        self.s3.as_ref().map_or("s3-obrazovka-1\nobrazovka=zatvorene\n".into(), robot_obrazovka::text)
    }
}

/// Celý deň (`casy` ako `robot_rozvrh=`). Film, ktorý má dobehnúť do konca, sa po 100 minútach skončí sám.
fn den(stupnica: StupnicaTv, casy: &str) -> (Vec<String>, Krabicka) {
    let mut m = Krabicka::nova(stupnica);
    let mut s = Stroj::novy(rozvrh(casy));
    s.nastav_skusku(casy == SKUSKA);
    let (mut riadky, mut teraz, mut film_od) = (Vec::new(), 7 * 3_600_000u64, None);
    s.nastav_beh_s(Some(10_000));
    let mut dalsi_stav = 0;
    while teraz < 24 * 3_600_000 {
        if m.film && film_od.is_none() {
            film_od = Some(teraz);
        } else if !m.film {
            film_od = None;
        }
        if film_od.is_some_and(|t| teraz >= t + 100 * 60_000) {
            m.film = false;
            s.vstup("DOMOV PREHRAVANIE 0", teraz);
        }
        if teraz >= dalsi_stav {
            dalsi_stav = teraz + 4_000;
            let st = crate::hyfa::Stav {
                smie: true,
                dovod: "-".into(),
                teplota: Some(55.0),
                film: m.film,
                obraz: !m.pohotovost,
                minuta_dna: Some((teraz / 60_000) as u32 % 1440),
                okno: None,
                okno_druh: "domacnosti".into(),
            };
            s.vstup(&st.riadok(), teraz);
        }
        s.tik(teraz, Some(DEN));
        let mut davka = Vec::new();
        for v in s.vezmi() {
            match v {
                Vystup::Kluc(k) => davka.push(k),
                Vystup::Riadok(r) => {
                    riadky.push(format!("{:02}:{:02} {r}", teraz / 3_600_000, teraz / 60_000 % 60))
                }
            }
        }
        if !davka.is_empty() {
            for r in m.klavesy(&davka) {
                assert!(crate::hyfa::riadok_pre_hyfu(&r) || !r.contains("bez pohybu"), "{r}");
                s.vstup(&format!("DOMOV {r}"), teraz + 50);
            }
            s.obrazovka(&m.obrazovka(), teraz + 100);
        }
        teraz = s.termin(teraz).min(dalsi_stav).max(teraz + 50);
    }
    (riadky, m)
}

fn rozlozenia() -> [(&'static str, StupnicaTv); 2] {
    let st = |s, v, p| StupnicaTv::pre(&MeraniaObrazovky::z_edid(s, v, p));
    [("mozaika", st(110, 62, VelkostPisma::Bezne)), ("po radoch", st(52, 29, VelkostPisma::Bezne))]
}

/// Kláves Domov a Späť od robota: v oboch rozloženiach skončí na Kinovni. Človeku sa Domov nemení.
#[test]
fn robot_na_domove_vzdy_najde_kinovnu() {
    let kinovna = PrvokDomova::Aplikacia(Aplikacia::MedialnyServer);
    let mut prve = Vec::new();
    for (meno, st) in rozlozenia() {
        for ine in
            [PrvokDomova::Pocasie, PrvokDomova::Zdroje, PrvokDomova::System(Aplikacia::Vypnut), kinovna]
        {
            let mut m = Krabicka::nova(st);
            m.domov.zamer(ine);
            let v = m.klavesy(&[Kluc::Domov, Kluc::Spat]);
            assert_eq!(m.domov.zamerany(), kinovna, "{meno}, z {ine:?}");
            assert!(v.last().is_some_and(|r| r.contains("MedialnyServer")), "{v:?}");
        }
        let mut m = Krabicka::nova(st);
        crate::tv_obrazovka::kluc_domova_tv(&mut m.domov, orchidea_tv::Kluc::Domov, false);
        prve.push(m.domov.zamerany());
    }
    assert_eq!(prve, [PrvokDomova::Aplikacia(Aplikacia::Lyra), PrvokDomova::Pocasie]);
}

/// Všetky úkony dňa prejdú až do konca v oboch rozloženiach; vynechať sa smie len to, čo sa do bloku nezmestí.
#[test]
fn typicky_den_na_skutocnych_obrazovkach() {
    for (meno, st) in rozlozenia() {
        let (r, m) = den(st, "7:30,10:00,15:00,18:30,-");
        let zle: Vec<_> = r
            .iter()
            .filter(|x| x.contains("vysledok=vynechane") && !x.contains("dovod=koniec_bloku"))
            .collect();
        assert!(zle.is_empty(), "{meno}: {zle:#?}\n{r:#?}");
        println!("== {meno} {:?}", m.poziadavky);
        r.iter().filter(|x| x.contains("vysledok=ok") || x.contains("den=")).for_each(|x| println!("{x}"));
    }
}

/// Krátka skúška: raz po štarte, do hodiny všetkých desať úkonov, každý druh požiadavky, potom už nič.
#[test]
fn kratka_skuska_do_hodiny_vsetko() {
    for (meno, st) in rozlozenia() {
        let (r, m) = den(st, SKUSKA);
        assert!(!r.iter().any(|x| x.contains("vysledok=vynechane")), "{meno}: {r:#?}");
        let suhrny: Vec<_> = r.iter().filter(|x| x.contains("ROBOT_MERANIE den=")).collect();
        assert_eq!(suhrny.len(), 1, "{suhrny:?}");
        assert!(suhrny[0].contains("blok=skuska uspesnych=12 vynechanych=0 filmov=9 "), "{suhrny:?}");
        assert!(suhrny[0].starts_with("07:") && suhrny[0].ends_with("dovody=- (H462)"), "{suhrny:?}");
        assert!(m.pohotovost, "na konci pohotovosť");
        for druh in ["zoznam", "hladanie", "detail", "prehravanie", "ine"] {
            assert!(m.poziadavky.get(druh).is_some_and(|&n| n > 0), "{meno} {druh}: {:?}", m.poziadavky);
        }
        println!("== skúška {meno} {:?} {}", m.poziadavky, suhrny[0]);
    }
}

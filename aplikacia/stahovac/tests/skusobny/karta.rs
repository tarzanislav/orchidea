//! Program s pripojenou vymyslenou Kinovnou a pomôcky na čítanie odpovedí mosta.

use super::kinovna::{self, Kinovna, OBNOVA, PODPIS, TOKEN};
use lyra_s3::klient::PrenosSiete;
use lyra_s3::tituly::odtlacok_servera;
use lyra_s3::{Klient, KrokTitulov, PametTokenov, ZapnuteTituly, ZoznamTitulov};
use orchidea_media::json::{self, Json};
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::Prostredie;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

/// Hodiny programu, ktoré skúška posúva: dvojhodinový film nehrá dve hodiny.
pub static CAS: AtomicI64 = AtomicI64::new(0);

/// Vety, ktoré program povedal človeku sám od seba, podľa priečinka programu.
static OZNAMY: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

pub fn oznamy(d: &Path) -> String {
    let v = OZNAMY.lock().unwrap();
    v.iter().filter(|x| x.0 == d).map(|x| x.1.as_str()).collect::<Vec<_>>().join("\n")
}

fn teraz() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

/// Program spárovaný s vymyslenou Kinovnou.
pub struct Skuska {
    pub h: Option<Hostitel>,
    pub d: PathBuf,
    pub k: Kinovna,
}

pub fn spusti(d: &Path) -> Hostitel {
    let p = Prostredie {
        priecinok: d.into(),
        ucet: None,
        hodiny: || teraz() + CAS.load(Ordering::SeqCst),
        pasmo_min: 60,
        uloz_ucet: |_, _| Ok(()),
        stahovac: stahovac_siete(),
        vyber_priecinka: false,
        tajne: kinovna::ulozisko(),
        ucty: super::ulozisko_uctov(),
        verejne: super::bez_stranok(),
        testovaci: false,
    };
    let d = d.to_path_buf();
    let udalost = move |u: String| {
        let oznam = json::rozober(u.as_bytes()).ok().and_then(|j| j.kluc("oznam").and_then(Json::text));
        OZNAMY.lock().unwrap().extend(oznam.map(|t| (d.clone(), t)));
    };
    Hostitel::spusti(p, super::bez_prepnutia(), None, udalost, |_| {}).unwrap()
}

/// Celý zoznam tak, ako ho načíta program, len bez čakania medzi stranami; `pred` = pred koľkými sekundami to bolo.
fn nacitaj_zoznam(d: &Path, k: &Kinovna, pred: i64) {
    let adresa = k.server.adresa();
    let tokeny = PametTokenov::s_tokenmi(kinovna::tokeny());
    let mut klient = Klient::novy(&adresa, Box::new(PrenosSiete::novy(None)), Box::new(tokeny)).unwrap();
    let mut z = ZoznamTitulov::novy(&odtlacok_servera(&adresa));
    let vsetko = ZapnuteTituly { filmy: true, serialy: true };
    let mut cas = teraz() - pred - 3600;
    while z.nacitava(vsetko) {
        let r = z.krok(cas, vsetko, &mut |f| klient.strana_titulov(f));
        assert!(matches!(r, KrokTitulov::Hotovo(_)), "{r:?}");
        cas += 3;
    }
    std::fs::create_dir_all(d.join("pamat")).unwrap();
    std::fs::write(d.join("pamat/kinovna-tituly.txt"), z.text()).unwrap();
}

impl Skuska {
    /// Program spárovaný so serverom, ktorý má toľko titulov; zoznam načítal pred `pred` sekundami.
    pub fn nova(meno: &str, filmov: usize, serialov: usize, pred: i64) -> Skuska {
        let d = std::env::temp_dir().join(format!("orchidea-karta-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let nastavenia = format!("priecinok={0}\nna_stiahnutie={0}\n", d.join("videa").display());
        std::fs::write(d.join("nastavenia.txt"), nastavenia).unwrap();
        let k = Kinovna::spusti(filmov, serialov);
        nacitaj_zoznam(&d, &k, pred);
        kinovna::sparuj(&d, &k.server.adresa());
        Skuska { h: Some(spusti(&d)), d, k }
    }

    pub fn h(&self) -> &Hostitel {
        self.h.as_ref().unwrap()
    }

    pub fn zavri(&mut self) {
        self.h.take().unwrap().ukonci();
    }

    pub fn posli(&self, t: &str) -> Json {
        let o = self.h().prikaz(t.into());
        for tajne in [TOKEN, OBNOVA, PODPIS, "/api/v1", &self.k.server.adresa()] {
            assert!(!o.contains(tajne), "{t}: {tajne} v odpovedi {o}");
        }
        json::rozober(o.as_bytes()).unwrap()
    }

    pub fn ok(&self, t: &str) -> Json {
        let o = self.posli(t);
        assert!(o.kluc("chyba").is_none(), "{t}: {}", o.zapis());
        o.kluc("ok").cloned().unwrap()
    }

    pub fn cakaj(&self, t: &str, f: impl Fn(&Json) -> bool) -> Json {
        let od = Instant::now();
        loop {
            let o = self.ok(t);
            if f(&o) {
                return o;
            }
            assert!(od.elapsed() < Duration::from_secs(20), "{t}: {}", o.zapis());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Odpoveď, keď sa už nenačítava.
    pub fn hotove(&self, t: &str) -> Json {
        self.cakaj(t, |o| !ano(o, "nacitava"))
    }

    /// Počká, kým server dostane, čo mu program práve posiela.
    pub fn cakaj_server(&self, co: &str, f: impl Fn(&Kinovna) -> bool) {
        let od = Instant::now();
        while !f(&self.k) {
            assert!(od.elapsed() < Duration::from_secs(20), "čakanie: {co}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Plagáty toho, čo je na obrazovke; pýta sa, kým nie sú všetky.
    pub fn plagaty(&self, o: &Json, pole: &str, tvar: &str) {
        let kluce: Vec<String> =
            o.kluc(pole).unwrap().prvky().iter().map(|p| format!(r#""{}""#, text(p, "kluc"))).collect();
        let t = format!(r#"{{"prikaz":"kn_plagaty","tvar":"{tvar}","kluce":[{}]}}"#, kluce.join(","));
        self.cakaj(&t, |o| matches!(o, Json::Objekt(v) if v.len() == kluce.len()));
    }

    pub fn uprac(mut self) {
        if self.h.is_some() {
            self.zavri();
        }
        let _ = std::fs::remove_dir_all(&self.d);
    }
}

pub fn ano(j: &Json, k: &str) -> bool {
    j.kluc(k).and_then(Json::logicka).unwrap_or(false)
}

pub fn text(j: &Json, k: &str) -> String {
    j.kluc(k).and_then(Json::text).unwrap_or_default()
}

pub fn cislo(j: &Json, k: &str) -> u64 {
    j.kluc(k).and_then(Json::cele).unwrap_or_else(|| panic!("{k}: {}", j.zapis()))
}

pub fn kluce(j: &Json, k: &str) -> Vec<String> {
    j.kluc(k).unwrap().prvky().iter().map(|p| text(p, "kluc")).collect()
}

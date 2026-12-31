//! **Karta LÝRA** cez most programu: priečinok s hudbou, albumy, hľadanie, rad, zoznamy, obľúbené, rádiá a odkazy pre
//! prehrávač. Zvuk je umelý, mená sú vymyslené, internet sa nepoužije.

mod skusobny;

use orchidea_media::json::{self, Json};
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::prehravanie::{ChybaZdroja, Dielo, Zdroj};
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::{Prostredie, ZiadostOkna};
use skusobny::hudba::flac;
use skusobny::karta::{ano, cislo, kluce, text};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Skuska {
    h: Hostitel,
    d: PathBuf,
    ziadosti: Arc<Mutex<Vec<ZiadostOkna>>>,
    udalosti: Arc<Mutex<Vec<String>>>,
}

fn spusti(d: &std::path::Path, testovaci: bool) -> Skuska {
    let (ziadosti, udalosti) = (Arc::<Mutex<Vec<_>>>::default(), Arc::<Mutex<Vec<_>>>::default());
    let p = Prostredie {
        priecinok: d.join("program"),
        ucet: None,
        hodiny: || 1_800_000_000,
        pasmo_min: 60,
        uloz_ucet: |_, _| Ok(()),
        stahovac: stahovac_siete(),
        vyber_priecinka: false,
        tajne: skusobny::kinovna::ulozisko(),
        ucty: skusobny::ulozisko_uctov(),
        verejne: skusobny::bez_stranok(),
        testovaci,
    };
    let (z, u) = (ziadosti.clone(), udalosti.clone());
    let h = Hostitel::spusti(
        p,
        skusobny::bez_prepnutia(),
        None,
        move |t| u.lock().unwrap().push(t),
        move |x| z.lock().unwrap().push(x),
    )
    .unwrap();
    Skuska { h, d: d.to_path_buf(), ziadosti, udalosti }
}

impl Skuska {
    /// Program a vedľa neho priečinok s hudbou: album Rieka (4), album Zima (2) a výberovka (2).
    fn nova(meno: &str) -> Skuska {
        let d = std::env::temp_dir().join(format!("orchidea-lyra-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("program")).unwrap();
        let nastavenia = format!("priecinok={0}\nna_stiahnutie={0}\n", d.join("videa").display());
        std::fs::write(d.join("program/nastavenia.txt"), nastavenia).unwrap();
        for (cesta, nazov, interpret, album, cislo, zaner) in [
            ("Rieka/1.flac", "Hmla", "Trio Lampáš", "Rieka", "1", "Jazz"),
            ("Rieka/2.flac", "Dve okná", "Trio Lampáš", "Rieka", "2", "Jazz"),
            ("Rieka/3.flac", "Čierny čaj", "Trio Lampáš", "Rieka", "3", "Jazz"),
            ("Rieka/4.flac", "Šepot", "Trio Lampáš", "Rieka", "4", "Jazz"),
            ("Zima/1.flac", "Sneh", "Hana Brezová", "Zima", "1", "Folk"),
            ("Zima/2.flac", "Hmla nad poľom", "Hana Brezová", "Zima", "2", "Folk"),
            ("Hity/1.flac", "Leto", "Severák", "Hity", "1", ""),
            ("Hity/2.flac", "Chata", "Hana Brezová", "Hity", "2", ""),
        ] {
            let z = [
                ("TITLE", nazov),
                ("ARTIST", interpret),
                ("ALBUM", album),
                ("TRACKNUMBER", cislo),
                ("GENRE", zaner),
            ];
            let c = d.join("Hudba").join(cesta);
            std::fs::create_dir_all(c.parent().unwrap()).unwrap();
            std::fs::write(c, flac(&z, None)).unwrap();
        }
        spusti(&d, false)
    }

    fn povedz(&self, t: &str) -> Result<Json, String> {
        let o = json::rozober(self.h.prikaz(t.into()).as_bytes()).unwrap();
        match o.kluc("chyba").and_then(Json::text) {
            Some(e) => Err(e),
            None => Ok(o.kluc("ok").unwrap().clone()),
        }
    }

    fn ok(&self, prikaz: &str, zvysok: &str) -> Json {
        let ciarka = if zvysok.is_empty() { "" } else { "," };
        let t = format!(r#"{{"prikaz":"{prikaz}"{ciarka}{zvysok}}}"#);
        self.povedz(&t).unwrap_or_else(|e| panic!("{t}: {e}"))
    }

    fn chyba(&self, prikaz: &str, zvysok: &str) -> String {
        self.povedz(&format!(r#"{{"prikaz":"{prikaz}",{zvysok}}}"#)).unwrap_err()
    }

    fn s_hudbou(meno: &str) -> Skuska {
        let s = Skuska::nova(meno);
        s.h.vybrana_hudba(s.d.join("Hudba"));
        s.cakaj_hudbu(8);
        s
    }

    fn cakaj_hudbu(&self, skladieb: u64) -> Json {
        let od = Instant::now();
        loop {
            let k = self.ok("ly_kniznica", "");
            if !ano(&k, "nacitava") && cislo(&k, "skladieb") == skladieb {
                return k;
            }
            assert!(od.elapsed() < Duration::from_secs(20), "{}", k.zapis());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Čo riadenie od posledného opýtania poslalo oknu.
    fn ziadosti(&self) -> Vec<ZiadostOkna> {
        std::thread::sleep(Duration::from_millis(30));
        std::mem::take(&mut *self.ziadosti.lock().unwrap())
    }

    fn otvor(&self, co: &str) -> Result<Dielo, ChybaZdroja> {
        self.h.otvor(co.into(), &|| true)
    }

    /// Pustí, čo riadenie poslalo prehrávaču.
    fn hraj(&self) -> Dielo {
        let z: Vec<_> = self.ziadosti().into_iter().filter(|z| *z != ZiadostOkna::ZmenaRadu).collect();
        let [ZiadostOkna::Prehraj(co)] = &z[..] else { panic!("{z:?}") };
        self.otvor(co).unwrap()
    }

    fn nazvy_radu(&self) -> Vec<String> {
        nazvy(&self.ok("ly_rad", r#""od":0"#), "polozky")
    }
}

impl Drop for Skuska {
    fn drop(&mut self) {
        self.h.ukonci();
        let _ = std::fs::remove_dir_all(&self.d);
    }
}

fn nazvy(o: &Json, pole: &str) -> Vec<String> {
    o.kluc(pole).unwrap().prvky().into_iter().map(|x| text(x, "nazov")).collect()
}

fn subor(d: &Dielo) -> String {
    let Zdroj::Subor(c) = &d.zdroj else { panic!("má byť zo súboru") };
    assert!(c.is_file());
    c.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn priecinok_albumy_a_hladanie() {
    let s = Skuska::nova("albumy");
    let k = s.ok("ly_kniznica", "");
    assert_eq!((text(&k, "stav"), ano(&k, "nacitava"), cislo(&k, "skladieb")), ("bez".into(), false, 0));
    assert!(s.ok("ly_radia", "").kluc("radia").unwrap().prvky().len() > 30, "rádiá idú aj bez priečinka");
    s.ok("ly_priecinok", r#""urob":"vyber""#);
    assert!(matches!(&s.ziadosti()[..], [ZiadostOkna::VyberHudbu(_)]));
    s.h.vybrana_hudba(s.d.join("Hudba"));
    let k = s.cakaj_hudbu(8);
    assert_eq!((cislo(&k, "albumov"), cislo(&k, "interpretov"), cislo(&k, "preskocenych")), (3, 2, 0));
    assert_eq!((text(&k, "stav"), nazvy(&k, "zanre")), ("hotova".into(), vec!["Folk".into(), "Jazz".into()]));
    let p = k.kluc("priecinky").unwrap().prvky()[0].clone();
    assert!(
        text(&p, "nazov").ends_with("› Hudba") && text(&p, "stav") == "hotovy" && cislo(&p, "skladieb") == 8
    );

    let o = s.ok("ly_albumy", r#""radenie":"nazov""#);
    assert_eq!(
        (cislo(&o, "celkom"), nazvy(&o, "polozky")),
        (3, vec!["Hity".into(), "Rieka".into(), "Zima".into()])
    );
    assert_eq!(o.kluc("pismena").unwrap().zapis(), r#"[["H",0],["R",1],["Z",2]]"#);
    let druha = s.ok("ly_albumy", r#""radenie":"nazov-","od":1,"pocet":1"#);
    assert_eq!((nazvy(&druha, "polozky"), druha.kluc("pismena").is_none()), (vec!["Rieka".into()], true));
    assert_eq!(nazvy(&s.ok("ly_albumy", r#""zanre":["Folk"]"#), "polozky"), ["Zima"]);
    let [hity, rieka, _] = &kluce(&o, "polozky")[..] else { panic!() };
    let a = s.ok("ly_album", &format!(r#""kluc":"{rieka}""#));
    assert_eq!(nazvy(&a, "skladby"), ["Hmla", "Dve okná", "Čierny čaj", "Šepot"]);
    assert_eq!(
        (text(&a, "interpret"), text(&a, "zaner"), ano(&a, "disky")),
        ("Trio Lampáš".into(), "Jazz".into(), false)
    );
    let a = s.ok("ly_album", &format!(r#""kluc":"{hity}""#));
    assert_eq!(
        (text(&a, "interpret"), a.kluc("interpret_kluc").unwrap().zapis()),
        ("Rôzni interpreti".into(), "null".into())
    );
    assert!(s.chyba("ly_album", r#""kluc":"a12""#).contains("už nie je"));

    let i = s.ok("ly_interpreti", "");
    assert_eq!(nazvy(&i, "polozky"), ["Hana Brezová", "Trio Lampáš"]);
    let hana = kluce(&i, "polozky")[0].clone();
    assert_eq!(nazvy(&s.ok("ly_interpret", &format!(r#""kluc":"{hana}""#)), "albumy"), ["Zima"]);
    let jej = s.ok("ly_skladby", &format!(r#""co":{{"druh":"interpret","kluc":"{hana}"}}"#));
    assert_eq!(nazvy(&jej, "polozky"), ["Sneh", "Hmla nad poľom", "Chata"], "aj z výberovky");

    let v = s.ok("ly_skladby", r#""co":{"druh":"skladby","radenie":"nazov"},"od":2,"pocet":3"#);
    assert_eq!(
        (cislo(&v, "celkom"), nazvy(&v, "polozky")),
        (8, vec!["Hmla".into(), "Hmla nad poľom".into(), "Chata".into()])
    );
    let h = s.ok("ly_hladaj", r#""hladat":"HMLA""#);
    let pocet = |k: &str| cislo(h.kluc(k).unwrap(), "celkom");
    assert_eq!((pocet("skladby"), pocet("albumy"), pocet("interpreti"), pocet("radia")), (2, 0, 0, 0));
    let prazdne = s.ok("ly_hladaj", r#""hladat":" ""#);
    assert!(
        ["skladby", "albumy", "interpreti", "radia"]
            .iter()
            .all(|k| cislo(prazdne.kluc(k).unwrap(), "celkom") == 0)
    );
    assert_eq!(s.ok("ly_obaly", &format!(r#""kluce":["{rieka}"]"#)).zapis(), "{}");

    // priečinok sa pamätá aj po novom spustení, odobratie ho zabudne
    s.h.ukonci();
    let n = spusti(&s.d, false);
    n.cakaj_hudbu(8);
    n.ok("ly_priecinok", &format!(r#""urob":"odober","id":"{}""#, text(&p, "id")));
    assert_eq!(text(&n.cakaj_hudbu(0), "stav"), "bez");
    let nastavenia = std::fs::read_to_string(n.d.join("program/nastavenia.txt")).unwrap();
    assert!(!nastavenia.contains("hudba="));
}

#[test]
fn rad_a_prehravac() {
    let s = Skuska::s_hudbou("rad");
    let rieka = s.ok("ly_skladby", r#""co":{"druh":"skladby","radenie":"pridane"}"#);
    assert_eq!(cislo(&rieka, "celkom"), 8);
    let albumy = s.ok("ly_albumy", r#""radenie":"nazov""#);
    let rieka = kluce(&albumy, "polozky")[1].clone();
    let co = format!(r#"{{"druh":"album","kluc":"{rieka}"}}"#);
    s.ok("ly_prehrat", &format!(r#""co":{co},"od":1"#));
    let d = s.hraj();
    assert_eq!(
        (subor(&d).as_str(), d.nazov.as_str(), d.podnazov.as_deref()),
        ("2.flac", "Dve okná", Some("Trio Lampáš · Rieka"))
    );
    assert_eq!(
        (d.predosly.as_ref().unwrap().nazov.as_str(), d.dalsi.as_ref().unwrap().nazov.as_str()),
        ("Hmla", "Čierny čaj")
    );
    let hra = s.ok("ly_hra", "");
    let co_hra = json::rozober(d.co.as_ref().unwrap().as_bytes()).unwrap();
    assert_eq!(text(hra.kluc("skladba").unwrap(), "kluc"), text(&co_hra, "kluc"));
    assert_eq!(
        (text(&co_hra, "druh"), cislo(&hra, "poradie"), cislo(&hra, "celkom")),
        ("skladba".into(), 2, 4)
    );

    // po konci si prehrávač vypýta ďalšiu, ale medzitým človek zaradil inú
    let sneh = s.ok("ly_skladby", r#""co":{"druh":"skladby","hladat":"sneh"}"#);
    let kluce_snehu = kluce(&sneh, "polozky");
    let o = s
        .ok("ly_zarad", &format!(r#""co":{{"druh":"kluce","kluce":["{}"]}},"kam":"dalsie""#, kluce_snehu[0]));
    let povedane = s.ziadosti();
    assert_eq!(
        (cislo(&o, "pridanych"), povedane),
        (1, vec![ZiadostOkna::ZmenaRadu]),
        "to, čo hrá, sa nepreruší"
    );
    assert_eq!(s.nazvy_radu(), ["Hmla", "Dve okná", "Sneh", "Čierny čaj", "Šepot"]);
    let d = s.otvor(d.po_konci.as_ref().unwrap()).unwrap();
    assert_eq!(d.nazov, "Sneh");
    // predošlá do štyroch sekúnd ide späť, potom na začiatok
    let predosla = d.predosly.unwrap().co;
    let neskor = predosla.replace('}', r#","poloha_ms":9000}"#);
    assert_eq!(s.otvor(&neskor).unwrap().nazov, "Sneh");
    assert_eq!(s.otvor(&predosla).unwrap().nazov, "Dve okná");

    let r = s.ok("ly_rad", r#""od":0"#);
    let k = |i: usize| cislo(r.kluc("polozky").unwrap().prvky()[i], "k");
    assert_eq!((cislo(&r, "teraz"), cislo(&r, "k")), (1, k(1)));
    s.ok("ly_rad_uprav", &format!(r#""urob":"presun","k":{},"na":0"#, k(4)));
    s.ok("ly_rad_uprav", &format!(r#""urob":"odober","k":{}"#, k(0)));
    assert_eq!(s.nazvy_radu(), ["Šepot", "Dve okná", "Sneh", "Čierny čaj"]);
    assert!(s.chyba("ly_rad_uprav", &format!(r#""urob":"odober","k":{}"#, k(1))).contains("hrá"));
    s.ok("ly_rad_uprav", r#""urob":"nahodne","ano":true"#);
    s.ok("ly_rad_uprav", r#""urob":"nahodne","ano":false"#);
    assert_eq!(s.nazvy_radu(), ["Šepot", "Dve okná", "Sneh", "Čierny čaj"]);
    s.ok("ly_rad_uprav", &format!(r#""urob":"pusti","k":{}"#, k(3)));
    let d = s.hraj();
    assert_eq!((d.nazov.as_str(), d.dalsi.is_none()), ("Čierny čaj", true), "posledná v rade");
    let koniec = s.otvor(d.po_konci.as_ref().unwrap()).unwrap_err();
    assert_eq!(koniec.text, "", "rad sa skončil, nie je to chyba");
    s.ok("ly_rad_uprav", r#""urob":"opakovat","ako":"vsetko""#);
    assert_eq!(s.otvor(d.po_konci.as_ref().unwrap()).unwrap().nazov, "Šepot");
    // uložený rad je zoznam, vyprázdnenie nechá hrajúcu
    let z = s.ok("ly_zoznam_uprav", r#""urob":"novy","nazov":"Z radu","co":{"druh":"rad"}"#);
    assert_eq!(cislo(&z, "pridanych"), 4);
    s.ok("ly_rad_uprav", r#""urob":"vyprazdni""#);
    assert_eq!(s.nazvy_radu(), ["Šepot"]);

    // zmazané súbory sa preskočia, posledný pokus je zrozumiteľná chyba bez cesty
    s.ok("ly_prehrat", &format!(r#""co":{co}"#));
    std::fs::remove_file(s.d.join("Hudba/Rieka/1.flac")).unwrap();
    assert_eq!(s.hraj().nazov, "Dve okná");
    let chyby = s.ok("ly_rad", r#""od":0"#);
    let chyby: Vec<bool> = chyby.kluc("polozky").unwrap().prvky().iter().map(|x| ano(x, "chyba")).collect();
    assert_eq!(chyby, [true, false, false, false]);
    std::fs::remove_dir_all(s.d.join("Hudba/Rieka")).unwrap();
    let e = s.otvor(r#"{"druh":"rad","krok":"dalsia"}"#).unwrap_err();
    assert!(e.text.contains("nenašiel") && !e.text.contains("Hudba"), "{}", e.text);
    // klik na riadok zoznamu, ktorý sa medzitým zmenil: hrá skladba, na ktorú človek klikol
    let klik = format!(r#""co":{{"druh":"skladby","radenie":"nazov"}},"od":0,"kluc":"{}""#, kluce_snehu[0]);
    s.ok("ly_prehrat", &klik);
    assert_eq!(s.hraj().nazov, "Sneh");
}

/// Prehrávač si ďalšiu skladbu otvorí vopred. Rad sa tým nepohne a každá zmena toho, čo má hrať potom, ju hneď zneplatní.
#[test]
fn dalsia_skladba_vopred() {
    let s = Skuska::s_hudbou("vopred");
    let albumy = s.ok("ly_albumy", r#""radenie":"nazov""#);
    let rieka = kluce(&albumy, "polozky")[1].clone();
    s.ok("ly_prehrat", &format!(r#""co":{{"druh":"album","kluc":"{rieka}"}}"#));
    let prva = s.hraj();
    let hudba = prva.hudba.as_ref().unwrap();
    assert_eq!((hudba.vyrovnat, hudba.ladenie, hudba.album), (true, false, true));
    let potom = || s.otvor(hudba.potom.as_ref().unwrap());
    let stav = || {
        let h = s.ok("ly_hra", "");
        (text(h.kluc("skladba").unwrap(), "nazov"), cislo(&h, "poradie"))
    };
    let platna = |d: &Dielo| d.hudba.as_ref().unwrap().platnost.plati();
    let druha = potom().unwrap();
    assert_eq!((subor(&druha).as_str(), druha.nazov.as_str(), platna(&druha)), ("2.flac", "Dve okná", true));
    assert_eq!(druha.podnazov.as_deref(), Some("Trio Lampáš · Rieka"));
    assert_eq!(stav(), ("Hmla".into(), 1), "rad sa nepohol");
    let naposledy = s.ok("ly_skladby", r#""co":{"druh":"naposledy"}"#);
    assert_eq!(cislo(&naposledy, "celkom"), 1, "čo len čaká, ešte nehralo");

    // zmena inde v rade pripravenú nezruší, zmena hneď za hrajúcou áno
    let sneh = kluce(&s.ok("ly_skladby", r#""co":{"druh":"skladby","hladat":"sneh"}"#), "polozky")[0].clone();
    let zarad = |kam: &str| {
        s.ok("ly_zarad", &format!(r#""co":{{"druh":"kluce","kluce":["{sneh}"]}},"kam":"{kam}""#));
    };
    s.ziadosti();
    zarad("koniec");
    assert!(platna(&druha) && s.ziadosti().is_empty());
    zarad("dalsie");
    assert!(!platna(&druha));
    assert_eq!(s.ziadosti(), [ZiadostOkna::ZmenaRadu]);
    let nova = potom().unwrap();
    assert_eq!((nova.nazov.as_str(), nova.hudba.as_ref().unwrap().album), ("Sneh", false));
    // náhodné poradie, presun, odobratie aj opakovanie jednej
    let r = s.ok("ly_rad", r#""od":0"#);
    let k: Vec<u64> = r.kluc("polozky").unwrap().prvky().iter().map(|x| cislo(x, "k")).collect();
    s.ok("ly_rad_uprav", &format!(r#""urob":"presun","k":{},"na":4"#, k[1]));
    assert!(!platna(&nova));
    let nova = potom().unwrap();
    assert_eq!(nova.nazov, "Dve okná");
    s.ok("ly_rad_uprav", &format!(r#""urob":"odober","k":{}"#, k[2]));
    assert!(!platna(&nova));
    let nova = potom().unwrap();
    assert_eq!(nova.nazov, "Čierny čaj");
    s.ok("ly_rad_uprav", r#""urob":"opakovat","ako":"jednu""#);
    assert!(!platna(&nova));
    assert_eq!(potom().unwrap().nazov, "Hmla");
    s.ok("ly_rad_uprav", r#""urob":"opakovat","ako":"nie""#);

    // pripravená zaznela: rad sa posunie presne na ňu
    let nova = potom().unwrap();
    let hra = s.otvor(nova.po_konci.as_ref().unwrap()).unwrap();
    assert_eq!((hra.nazov.as_str(), hra.co == nova.co), ("Čierny čaj", true));
    assert_eq!((stav(), platna(&nova)), (("Čierny čaj".into(), 2), false));
    // keby ju človek medzitým z radu vyhodil, ide sa na ďalšiu
    let nova = potom().unwrap();
    s.ok("ly_rad_uprav", &format!(r#""urob":"odober","k":{}"#, k[4]));
    assert_eq!(nova.nazov, "Šepot");
    assert_eq!(s.otvor(nova.po_konci.as_ref().unwrap()).unwrap().nazov, "Sneh");
    // na konci radu a keď súbor zmizol, niet čo pripraviť; rozhodne sa až po konci skladby
    s.ok("ly_rad_uprav", r#""urob":"vyprazdni""#);
    assert_eq!(potom().unwrap_err().text, "");
    zarad("dalsie");
    std::fs::remove_dir_all(s.d.join("Hudba/Zima")).unwrap();
    assert_eq!(potom().unwrap_err().text, "");
}

#[test]
fn zvuk_ton_a_vizualizer() {
    let s = Skuska::s_hudbou("zvuk");
    s.ok("ly_prehrat", r#""co":{"druh":"skladby"}"#);
    let d = s.hraj();
    let ton = || s.ok("ly_hra", "").kluc("ton_a").unwrap().zapis();
    assert_eq!(ton(), "null");
    let udalosti = || s.udalosti.lock().unwrap().len();
    std::thread::sleep(Duration::from_millis(250));
    let pred = udalosti();
    d.hudba.as_ref().unwrap().ton_a.povedz(Some(441.96));
    std::thread::sleep(Duration::from_millis(300));
    assert!(udalosti() > pred, "stránka sa o tom dozvie");
    assert_eq!(ton(), "442.0");
    let po = udalosti();
    d.hudba.as_ref().unwrap().ton_a.povedz(Some(442.04));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(udalosti(), po, "to isté číslo nikoho nebudí");
    s.otvor(r#"{"druh":"rad","krok":"dalsia"}"#).unwrap();
    assert_eq!(ton(), "null", "nová skladba sa meria od začiatku");

    s.ziadosti();
    s.ok("ly_zvuk", "");
    s.ok("ly_zvuk", r#""vizualizer":true"#);
    assert!(s.ziadosti().is_empty());
    s.ok("ly_zvuk", r#""ladenie":true"#);
    s.ok("ly_vizualizer", r#""ano":true"#);
    s.ok("ly_vizualizer", r#""ano":false"#);
    let cakane =
        [ZiadostOkna::ZvukHudby(true, true), ZiadostOkna::Vizualizer(true), ZiadostOkna::Vizualizer(false)];
    assert_eq!(s.ziadosti(), cakane);
    let d = s.otvor(r#"{"druh":"rad","krok":"dalsia"}"#).unwrap();
    assert!(d.hudba.unwrap().ladenie);
}

#[test]
fn zoznamy_oblubene_a_naposledy_hrane() {
    let s = Skuska::s_hudbou("moje");
    let v = s.ok("ly_skladby", r#""co":{"druh":"skladby","radenie":"nazov"}"#);
    let sk = kluce(&v, "polozky");
    let album = kluce(&s.ok("ly_albumy", r#""radenie":"nazov""#), "polozky")[2].clone();
    let radio = kluce(&s.ok("ly_radia", ""), "radia")[3].clone();
    for k in [&sk[0], &sk[1], &album, &radio] {
        s.ok("ly_oblub", &format!(r#""kluc":"{k}","ano":true"#));
    }
    s.ok("ly_oblub", &format!(r#""kluc":"{}","ano":false"#, sk[0]));
    assert!(!s.chyba("ly_oblub", r#""kluc":"s1","ano":true"#).is_empty());
    let o = s.ok("ly_oblubene", "");
    assert_eq!(
        (kluce(&o, "radia"), kluce(&o, "albumy"), cislo(&o, "skladieb")),
        (vec![radio], vec![album], 1)
    );
    let moje = s.ok("ly_skladby", r#""co":{"druh":"oblubene"}"#);
    assert_eq!(kluce(&moje, "polozky"), [sk[1].clone()]);
    assert!(ano(moje.kluc("polozky").unwrap().prvky()[0], "oblubena"));

    let z = s.ok("ly_zoznam_uprav", r#""urob":"novy","nazov":" Do auta ""#);
    let zk = text(&z, "kluc");
    let co = format!(r#""co":{{"druh":"kluce","kluce":["{}","{}"]}}"#, sk[2], sk[3]);
    let pridaj = |ma_byt: u64| {
        let o = s.ok("ly_zoznam_uprav", &format!(r#""urob":"pridaj","kluc":"{zk}",{co}"#));
        assert_eq!((text(&o, "nazov"), cislo(&o, "pridanych")), ("Do auta".into(), ma_byt));
    };
    pridaj(2);
    pridaj(0);
    let druhy = s.ok("ly_zoznam_uprav", r#""urob":"novy","nazov":"Do auta""#);
    assert_eq!(text(&druhy, "nazov"), "Do auta 2");
    let e = s.chyba("ly_zoznam_uprav", &format!(r#""urob":"premenuj","kluc":"{zk}","nazov":"Do auta 2""#));
    assert!(e.contains("už máš"));
    s.ok("ly_zoznam_uprav", &format!(r#""urob":"zmaz","kluc":"{}""#, text(&druhy, "kluc")));
    s.ok("ly_zoznam_uprav", &format!(r#""urob":"presun","kluc":"{zk}","skladba":"{}","na":0"#, sk[3]));
    let obsah =
        || kluce(&s.ok("ly_skladby", &format!(r#""co":{{"druh":"zoznam","kluc":"{zk}"}}"#)), "polozky");
    assert_eq!(obsah(), [sk[3].clone(), sk[2].clone()]);
    s.ok("ly_zoznam_uprav", &format!(r#""urob":"odober","kluc":"{zk}","skladba":"{}""#, sk[3]));
    assert_eq!(obsah(), [sk[2].clone()]);

    // hranie sa zapíše do Naposledy hraných a všetko prežije nové spustenie
    s.ok("ly_prehrat", &format!(r#""co":{{"druh":"zoznam","kluc":"{zk}"}}"#));
    s.hraj();
    s.ok("ly_zvuk", r#""ladenie":true"#);
    s.h.ukonci();
    let n = spusti(&s.d, false);
    n.cakaj_hudbu(8);
    let naposledy = n.ok("ly_skladby", r#""co":{"druh":"naposledy"}"#);
    assert_eq!(kluce(&naposledy, "polozky"), [sk[2].clone()]);
    assert_eq!(nazvy(&Json::Objekt(vec![("z".into(), n.ok("ly_zoznamy", ""))]), "z"), ["Do auta"]);
    assert_eq!(n.ok("ly_zvuk", "").zapis(), r#"{"vyrovnat":true,"ladenie":true,"vizualizer":false}"#);
    n.ok("ly_naposledy_vymaz", "");
    assert_eq!(cislo(&n.ok("ly_skladby", r#""co":{"druh":"naposledy"}"#), "celkom"), 0);
}

#[test]
fn radia_a_sukromie() {
    let s = Skuska::nova("radia");
    let o = s.ok("ly_radia", "");
    let prve = o.kluc("radia").unwrap().prvky()[0].clone();
    assert_eq!(
        (text(&prve, "krajina"), text(&prve, "stav"), ano(&prve, "vlastne")),
        ("Slovensko".into(), "dobre".into(), false)
    );
    assert!(text(&prve, "farba").starts_with('#') && !text(&prve, "kvalita").is_empty());
    let temy: Vec<String> = o.kluc("temy").unwrap().prvky().into_iter().filter_map(Json::text).collect();
    assert!(temy.contains(&"Jazz".to_string()) && temy.contains(&"Vážna hudba".to_string()), "{temy:?}");
    // adresa, na ktorej nik nepočúva
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let adresa = format!("http://{}/tajna-cesta", l.local_addr().unwrap());
    drop(l);
    assert!(s.chyba("ly_radio_pridaj", r#""nazov":"X","adresa":"radio.example""#).starts_with("Adresa má"));
    assert!(s.chyba("ly_radio_pridaj", r#""nazov":" ","adresa":"http://radio.example""#).contains("názov"));
    let p =
        s.ok("ly_radio_pridaj", &format!(r#""nazov":"Moje rádio","adresa":"{adresa}","krajina":"Česko""#));
    let k = text(&p, "kluc");
    let moje = || s.ok("ly_radia", "").kluc("radia").unwrap().prvky()[0].clone();
    let od = Instant::now();
    while text(&moje(), "stav") == "overuje" {
        assert!(od.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(20));
    }
    let r = moje();
    assert_eq!(
        (text(&r, "kluc"), text(&r, "stav"), text(&r, "krajina")),
        (k.clone(), "chyba".into(), "Česko".into())
    );
    assert!(s.chyba("ly_radio_pridaj", &format!(r#""nazov":"Y","adresa":"{adresa}""#)).contains("už máš"));

    // prehrávač: susedia sú rádiá vedľa, adresa sa nikde neukáže
    let d = s.otvor(&format!(r#"{{"druh":"radio","kluc":"{k}"}}"#)).unwrap();
    assert!(matches!(d.zdroj, Zdroj::Zive(_)) && d.nazov == "Moje rádio");
    assert_eq!(d.dalsi.as_ref().unwrap().nazov, text(&prve, "nazov"));
    let hra = s.ok("ly_hra", "");
    assert_eq!(text(hra.kluc("radio").unwrap(), "kluc"), k);
    assert_eq!(cislo(s.ok("ly_hladaj", r#""hladat":"moje radio""#).kluc("radia").unwrap(), "celkom"), 1);
    s.ok("ly_radio_uprav", &format!(r#""urob":"premenuj","kluc":"{k}","nazov":"Naše""#));
    assert_eq!(text(&moje(), "nazov"), "Naše");
    s.ok("ly_radio_uprav", &format!(r#""urob":"odober","kluc":"{k}""#));
    assert!(!ano(&moje(), "vlastne"));
    assert!(
        s.chyba("ly_radio_uprav", &format!(r#""urob":"odober","kluc":"{}""#, text(&prve, "kluc")))
            .contains("vlastné")
    );
    let vsetko = format!("{d:?} {:?} {}", s.udalosti.lock().unwrap(), s.ok("ly_radia", "").zapis());
    assert!(!vsetko.contains("tajna-cesta") && !vsetko.contains("127.0.0.1"));
}

#[test]
fn testovaci_rezim_je_bez_hudby() {
    let d = std::env::temp_dir().join(format!("orchidea-lyra-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("program")).unwrap();
    let s = spusti(&d, true);
    assert_eq!(text(&s.ok("ly_kniznica", ""), "stav"), "bez");
    assert!(s.chyba("ly_priecinok", r#""urob":"vyber""#).contains("testovacom"));
    assert!(s.chyba("ly_radio_pridaj", r#""nazov":"X","adresa":"http://x.example/""#).contains("testovacom"));
    assert!(s.otvor(r#"{"druh":"radio","kluc":"r1"}"#).is_err());
}

/// Meranie príkazov nad 20 000 skladbami: `cargo test --release --test lyra -- --ignored --nocapture`.
#[test]
#[ignore = "meranie, vyrobí 20 000 súborov"]
fn prikazy_nad_velkou_kniznicou() {
    let pamat = || {
        let t = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let r = t.lines().find_map(|r| r.strip_prefix("VmRSS:"));
        r.and_then(|r| r.trim().trim_end_matches(" kB").parse::<u64>().ok()).unwrap_or(0) / 1000
    };
    let s = Skuska::nova("velka");
    for i in 0..20_000usize {
        let (kapela, album) = (i / 13 % 300, i / 13);
        let n = [
            format!("Skladba {} číslo {i}", ["Hmla", "Čaj", "Dážď", "Šepot"][i % 4]),
            format!("Kapela {kapela}"),
            format!("Album {album}"),
            (i % 13 + 1).to_string(),
        ];
        let z = [
            ("TITLE", &*n[0]),
            ("ARTIST", &*n[1]),
            ("ALBUM", &*n[2]),
            ("TRACKNUMBER", &*n[3]),
            ("GENRE", "Jazz"),
        ];
        let c = s.d.join(format!("Hudba/{kapela}/{album}/{}.flac", i % 13));
        std::fs::create_dir_all(c.parent().unwrap()).unwrap();
        std::fs::write(c, flac(&z, None)).unwrap();
    }
    let predtym = pamat();
    s.h.vybrana_hudba(s.d.join("Hudba"));
    s.cakaj_hudbu(20_008);
    println!("pamäť programu {predtym} → {} MB", pamat());
    let vsetky = r#"{"druh":"skladby","radenie":"nazov"}"#;
    for (co, prikaz, zvysok) in [
        ("prvá strana skladieb", "ly_skladby", format!(r#""co":{vsetky},"pocet":100"#)),
        ("ďalšia strana skladieb", "ly_skladby", format!(r#""co":{vsetky},"od":9000,"pocet":100"#)),
        ("albumy", "ly_albumy", r#""radenie":"interpret","pocet":100"#.into()),
        ("hľadanie", "ly_hladaj", r#""hladat":"caj 1""#.into()),
        ("hľadanie iné", "ly_hladaj", r#""hladat":"s""#.into()),
        ("prehrať všetko náhodne", "ly_prehrat", format!(r#""co":{vsetky},"nahodne":true"#)),
        ("rad", "ly_rad", r#""pocet":100"#.into()),
        ("náhodne vypnúť", "ly_rad_uprav", r#""urob":"nahodne","ano":false"#.into()),
        ("čo hrá", "ly_hra", String::new()),
    ] {
        let od = Instant::now();
        let o = s.ok(prikaz, &zvysok);
        println!("{co}: {:?}, odpoveď {} kB", od.elapsed(), o.zapis().len() / 1000);
    }
}

//! Skúšky celého motora nad vymysleným priečinkom meraní: príkaz stránky dnu, odpoveď von.

use crate::most::Most;
use crate::nastavenie;
use crate::system::{System, Zberac};
use crate::ukazka::{Scena, TERAZ, Ukazka, vytvor};
use orchidea_media::json::{self, Json};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Systém bez okien: zapisuje si, čo od neho motor chcel.
#[derive(Default)]
struct Nahrada {
    nebezi: AtomicBool,
    volane: Mutex<Vec<String>>,
}

impl Nahrada {
    fn zapis(&self, t: String) {
        self.volane.lock().unwrap().push(t);
    }
}

struct Spusteny(bool);

impl System for Nahrada {
    fn ukaz(&self, co: &Path) {
        self.zapis(format!("ukaz {}", co.file_name().unwrap().to_string_lossy()));
    }
    fn poznamky(&self, subor: &Path) {
        self.zapis(format!("poznamky {}", subor.file_name().unwrap().to_string_lossy()));
    }
    fn uloz_ako(&self, meno: &str, _: &str, _: &str) -> Option<PathBuf> {
        self.zapis(format!("uloz_ako {meno}"));
        None
    }
    fn vyber_priecinok(&self, zaciatok: &Path) -> Option<PathBuf> {
        Some(zaciatok.into())
    }
    fn volne_miesto(&self, _: &Path) -> Option<u64> {
        Some(212 << 30)
    }
    fn zberac(&self) -> Box<dyn Zberac> {
        Box::new(Spusteny(!self.nebezi.load(Ordering::Relaxed)))
    }
}

impl Zberac for Spusteny {
    fn bezi(&self) -> bool {
        self.0
    }
    fn rozumie(&self) -> bool {
        self.0
    }
    fn nainstaluj(&self) -> bool {
        self.0
    }
    fn ukonci(&self) -> bool {
        self.0
    }
    fn ukonci_hned(&self) -> bool {
        self.0
    }
    fn program(&self) -> Option<PathBuf> {
        Some("zberac".into())
    }
}

struct Skuska {
    kde: PathBuf,
    u: Ukazka,
    most: Most,
    system: Arc<Nahrada>,
    cas: Arc<AtomicU64>,
}

impl Drop for Skuska {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.kde);
    }
}

impl Skuska {
    fn nova(meno: &str, scena: Scena) -> Skuska {
        let kde = std::env::temp_dir().join(format!("orchidea-zberac-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&kde);
        let u = vytvor(&kde, scena).unwrap();
        let (system, cas) = (Arc::new(Nahrada::default()), Arc::new(AtomicU64::new(TERAZ)));
        let c = cas.clone();
        let most =
            Most::novy(u.nastavenia.clone(), Box::new(move || c.load(Ordering::Relaxed)), system.clone());
        Skuska { kde, u, most, system, cas }
    }

    fn surovo(&self, prikaz: &str) -> String {
        self.most.prikaz(prikaz)
    }

    fn ok(&self, prikaz: &str) -> Json {
        let t = self.surovo(prikaz);
        json::rozober(t.as_bytes()).unwrap().kluc("ok").unwrap_or_else(|| panic!("{prikaz} → {t}")).clone()
    }

    fn chyba(&self, prikaz: &str) -> String {
        let t = self.surovo(prikaz);
        json::rozober(t.as_bytes())
            .unwrap()
            .kluc("chyba")
            .and_then(Json::text)
            .unwrap_or_else(|| panic!("{t}"))
    }

    fn strana(&self, co: &str) -> Json {
        self.ok(&format!(r#"{{"prikaz":"obnov","co":"{co}"}}"#))
    }

    fn posun(&self, s: u64) {
        self.cas.fetch_add(s, Ordering::Relaxed);
    }

    fn pripis(&self, riadok: &str) {
        let p = self.u.merania.join("_dennik-servera.txt");
        let mut f = std::fs::OpenOptions::new().append(true).open(p).unwrap();
        f.write_all(riadok.as_bytes()).unwrap();
    }
}

fn prvky(j: &Json) -> Option<&[Json]> {
    match j {
        Json::Pole(p) => Some(p),
        _ => None,
    }
}

/// `a.b.0.c`
fn pri<'a>(j: &'a Json, cesta: &str) -> &'a Json {
    cesta.split('.').fold(j, |j, k| {
        let x = match k.parse::<usize>() {
            Ok(i) => prvky(j).and_then(|p| p.get(i)),
            Err(_) => j.kluc(k),
        };
        x.unwrap_or_else(|| panic!("chýba {k} z {cesta}"))
    })
}

fn text(j: &Json, cesta: &str) -> String {
    pri(j, cesta).text().unwrap_or_else(|| panic!("{cesta} nie je text"))
}

fn dlzka(j: &Json, cesta: &str) -> usize {
    prvky(pri(j, cesta)).map_or(0, <[Json]>::len)
}

fn stavy(j: &Json) -> Vec<String> {
    prvky(pri(j, "stav.krabicky")).unwrap().iter().map(|k| text(k, "stav")).collect()
}

const TRI: &str = "RPi 3 B+ kovový chladič (02-00-00-00-00-03)";

#[test]
fn bezny_den_ako_v_navrhu() {
    let s = Skuska::nova("bezny", Scena::Bezny);
    let j = s.strana("prehlad");
    assert_eq!(stavy(&j), ["ok", "ok", "neozyva", "vypnuta", "pracuje", "zasah", "ok"]);
    assert_eq!(text(&j, "obsah.nadpis"), "Jedna vec potrebuje tvoju pozornosť");
    assert_eq!(
        text(&j, "obsah.veta"),
        "Je vypísaná nižšie aj s tým, čo urobiť. Inak: 5 krabičiek beží, 1 je vypnutá, 1 sa neozýva."
    );
    assert_eq!(dlzka(&j, "obsah.treba"), 1);
    assert_eq!(text(&j, "obsah.treba.0.nadpis"), "06 RPi 5 sa prehrieva – 72 °C");
    assert_eq!(text(&j, "obsah.vediet.0.nadpis"), "03 RPi 3 B+ sa 42 min neozýva");
    assert_eq!(text(&j, "obsah.vediet.1.nadpis"), "Nová verzia zberača 30. 12. 14:20 je pripravená");
    assert_eq!(text(&j, "obsah.dnes.0.text"), "meraní, z toho 8 dokončených");
    assert_eq!(text(&j, "stav.spojenie.text"), "Spojené so serverom zberača · výmena údajov pred 2 min");
    // vypnutá krabička je sivá a nikde nie je úlohou
    assert!(!s.surovo(r#"{"prikaz":"obnov","co":"prehlad"}"#).contains("04 RPi 3 B+ sa"));
}

#[test]
fn pokoj_a_prve_spustenie() {
    let s = Skuska::nova("pokoj", Scena::Pokoj);
    let j = s.strana("prehlad");
    assert_eq!(stavy(&j), ["ok", "ok", "ok", "vypnuta", "ok", "ok", "ok"]);
    assert_eq!(text(&j, "obsah.nadpis"), "Všetko je v poriadku");
    assert_eq!(dlzka(&j, "obsah.treba"), 0);
    let j = s.strana("merania");
    assert_eq!(text(&j, "obsah.riadky.5.znamka.text"), "Dobré", "61 °C je nad cieľom");
    assert!(text(&j, "obsah.teraz.0.text").starts_with("Teraz nemeria žiadna krabička."));

    let s = Skuska::nova("prazdne", Scena::Prazdne);
    let j = s.strana("prehlad");
    assert_eq!(dlzka(&j, "stav.krabicky"), 0);
    assert_eq!(
        text(&j, "stav.spojenie.text"),
        "Server zberača sa zatiaľ neozval · údaje prijíma tento počítač"
    );
    for co in ["merania", "grafy", "aktualizacie", "dennik", "nastavenia"] {
        s.strana(co);
    }
    assert!(matches!(pri(&s.strana("grafy"), "obsah"), Json::Null));
}

#[test]
fn mlciaci_server_nie_je_uloha() {
    let s = Skuska::nova("bezservera", Scena::BezSpojenia);
    let j = s.strana("prehlad");
    assert_eq!(stavy(&j)[6], "neozyva");
    assert_eq!(dlzka(&j, "obsah.treba"), 0);
    assert_eq!(text(&j, "obsah.nadpis"), "Server zberača neodpovedá");
    assert_eq!(text(&j, "obsah.vediet.0.nadpis"), "Server zberača (07) neodpovedá od 13:48");
    assert_eq!(text(&j, "stav.oznam.nadpis"), "Bez spojenia so serverom zberača od 13:48.");
    let j = s.ok(r#"{"prikaz":"obnov","co":"krabicka","c":7}"#);
    assert_eq!(text(&j, "obsah.oznam.nadpis"), "Server neodpovedá od 13:48.");
}

#[test]
fn zberac_nebezi() {
    let s = Skuska::nova("nebezi", Scena::Bezny);
    s.system.nebezi.store(true, Ordering::Relaxed);
    // stojí už dve hodiny: krabičky ostanú, ako boli, a nie sú z toho falošné poplachy
    s.posun(2 * 3600);
    let j = s.strana("prehlad");
    assert_eq!(text(&j, "obsah.treba.0.nadpis"), "Zberač na tomto počítači nebeží");
    assert_eq!(text(&j, "obsah.treba.0.tlacidla.0.urob"), "spusti");
    assert_eq!(stavy(&j), ["ok", "ok", "neozyva", "vypnuta", "pracuje", "zasah", "ok"]);
    assert_eq!(text(&j, "stav.oznam.text"), "Všetko v tomto okne je z 14:31.");
    assert!(s.chyba(r#"{"prikaz":"instaluj"}"#).contains("nebeží"));
}

#[test]
fn znacka_nepouzivam_zmizne_ked_sa_krabicka_ozve() {
    let s = Skuska::nova("nepouzivam", Scena::Bezny);
    s.ok(r#"{"prikaz":"nepouzivam","c":3,"ano":true}"#);
    let j = s.strana("prehlad");
    assert_eq!(stavy(&j)[2], "vypnuta");
    assert_eq!(text(&j, "stav.krabicky.2.co"), "Označená ako nepoužívaná");
    assert_eq!(dlzka(&j, "obsah.vediet"), 1, "už sa na ňu neupozorňuje");
    assert!(nastavenie::citaj(&s.u.nastavenia).contains("nepouzivane=3@2026-12-30 14:32"));
    // ozvala sa: značka zmizne sama aj zo súboru, ostatné nastavenie ostane
    s.posun(3600);
    s.pripis(&format!("2026-12-30 15:30:00  03 {TRI}: TV (A8): TV DOMOV_POKOJ obraz=domov teplota=47.0 (40.0-60.0) takt=600/1200\r\n"));
    let j = s.strana("prehlad");
    assert_eq!(stavy(&j)[2], "ok");
    let t = nastavenie::citaj(&s.u.nastavenia);
    assert!(nastavenie::nepouzivane(&t).is_empty() && t.contains("priecinok="), "{t}");
    // ručné zrušenie
    s.ok(r#"{"prikaz":"nepouzivam","c":4,"ano":true}"#);
    s.ok(r#"{"prikaz":"nepouzivam","c":4,"ano":false}"#);
    assert_eq!(stavy(&s.strana("prehlad"))[3], "vypnuta");
    assert!(nastavenie::nepouzivane(&nastavenie::citaj(&s.u.nastavenia)).is_empty());
}

#[test]
fn bez_zmeny_nema_stranka_co_kreslit() {
    let s = Skuska::nova("znacka", Scena::Bezny);
    let z = text(&s.strana("dennik"), "znacka");
    let otazka = |z: &str| format!(r#"{{"prikaz":"obnov","co":"dennik","znacka":"{z}"}}"#);
    assert!(matches!(s.ok(&otazka(&z)), Json::Null));
    s.pripis(&format!("2026-12-30 14:32:04  03 {TRI}: vypína sa\r\n"));
    let j = s.ok(&otazka(&z));
    assert_ne!(text(&j, "znacka"), z);
    // nová minúta mení slová ako „pred 2 min“
    let z = text(&j, "znacka");
    s.posun(60);
    assert!(!matches!(s.ok(&otazka(&z)), Json::Null));
}

#[test]
fn dennik_sa_da_prehladat() {
    let s = Skuska::nova("dennik", Scena::Bezny);
    let j = s.ok(r#"{"prikaz":"obnov","co":"dennik","druh":"aktualizacie","krabicka":4}"#);
    assert_eq!(text(&j, "obsah.riadky.0.den"), "Včera, utorok 29. decembra");
    assert!(dlzka(&j, "obsah.riadky") >= 2);
    let j = s.ok(r#"{"prikaz":"obnov","co":"dennik","hladaj":"OHLASILA vypnutie"}"#);
    assert_eq!(dlzka(&j, "obsah.riadky"), 1);
    assert_eq!(text(&j, "obsah.riadky.0.text"), "Krabička ohlásila vypnutie.");
    // server po svojom štarte ohlási ticho znova, v Denníku ostane raz
    let ticho =
        || dlzka(&s.ok(r#"{"prikaz":"obnov","co":"dennik","hladaj":"prestala sa ozyvat"}"#), "obsah.riadky");
    assert_eq!(ticho(), 1);
    s.pripis(&format!("2026-12-30 14:32:01  03 {TRI}: neozvala sa 30 min – je vypnutá? (A3)\r\n"));
    assert_eq!(ticho(), 1);
    // technické záznamy sú len „pre vývoj“ a surové merané riadky v zozname nie sú
    let j = s.ok(r#"{"prikaz":"obnov","co":"dennik","druh":"vyvoj"}"#);
    let r = prvky(pri(&j, "obsah.riadky")).unwrap();
    assert!(!r.is_empty() && r.iter().all(|x| pri(x, "vyvoj").logicka() == Some(true)));
    let t = s.surovo(r#"{"prikaz":"obnov","co":"dennik"}"#);
    assert!(!t.contains("DOMOV_POKOJ") && !t.contains("aktualizacia-klic"));
}

#[test]
fn verzie_v_grafe_idu_od_najstarsej() {
    // krabička 03 merala staršiu verziu neskôr ako 01 novšiu
    let j = Skuska::nova("verzie", Scena::Bezny).strana("grafy");
    let v: Vec<String> =
        prvky(pri(&j, "obsah.hevc.nazvy")).unwrap().iter().map(|x| x.text().unwrap()).collect();
    assert_eq!(v.last().map(String::as_str), Some("30. 12. 14:20"), "{v:?}");
    assert_eq!(dlzka(&j, "obsah.hevc.rady.0.body"), v.len());
}

#[test]
fn stranka_krabicky_a_povely() {
    let s = Skuska::nova("krabicka", Scena::Bezny);
    let j = s.ok(r#"{"prikaz":"obnov","co":"krabicka","c":6}"#);
    assert_eq!(text(&j, "obsah.oznam.nadpis"), "Prehrieva sa – 72 °C, strop je 70 °C.");
    assert_eq!(text(&j, "obsah.meranie.znamka.text"), "Zlé");
    assert_eq!(dlzka(&j, "obsah.iskra.body"), 14);
    s.ok(r#"{"prikaz":"otvor","co":"zaznam","c":6}"#);
    s.ok(r#"{"prikaz":"otvor","co":"merania"}"#);
    assert!(s.chyba(r#"{"prikaz":"otvor","co":"meranie","c":99}"#).contains("v zozname nie je"));
    s.ok(r#"{"prikaz":"export","format":"xlsx"}"#);
    let v = s.system.volane.lock().unwrap().clone();
    assert_eq!(
        v,
        ["poznamky 01-zaznam.txt", "ukaz ZBER_MERANI", "uloz_ako ORCHIDEA merania 2026-12-30.xlsx"]
    );
}

#[test]
fn nastavenia_a_zapisnik() {
    let s = Skuska::nova("nastavenia", Scena::Bezny);
    let j = s.ok(r#"{"prikaz":"nastavenia"}"#);
    assert_eq!(text(&j, "limity.0"), "30. 12. 9:10 · 41 %");
    let j = s.ok(r#"{"prikaz":"limit","n":"44"}"#);
    assert_eq!(text(&j, "0"), "30. 12. 14:32 · 44 %");
    assert_eq!(s.chyba(r#"{"prikaz":"limit","n":"140"}"#), "Napíš číslo od 0 do 100.");
    assert_eq!(s.chyba(r#"{"prikaz":"zmaz"}"#), "neznámy príkaz");
    assert_eq!(s.chyba("{"), "neplatný príkaz");
    // uložený kľúč sa do stránky nedostane
    std::fs::write(
        s.u.nastavenia.join(sklenik_merania::sledovanie::SUBOR),
        "adresa=https://sluzba.example\ntoken=tajnykluc1234567890\ntmdb=tajnydruhy1234567890\n",
    )
    .unwrap();
    let t = s.surovo(r#"{"prikaz":"nastavenia"}"#);
    assert!(!t.contains("tajny"), "{t}");
    // bez zberača na počítači: pravdivé hlásenie, nie prázdne okno
    std::fs::remove_file(s.u.nastavenia.join("zberac.txt")).unwrap();
    assert_eq!(s.chyba(r#"{"prikaz":"nastavenia"}"#), "Priečinok meraní nie je nastavený.");
}

#[test]
fn nic_v_priecinku_merani_sa_nemeni() {
    fn odtlacok(p: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
        let mut v = Vec::new();
        for e in std::fs::read_dir(p).unwrap().flatten() {
            // nie `e.metadata()`: Windows v zozname priečinka dáva časy, ktoré obnovuje až neskôr
            let m = std::fs::metadata(e.path()).unwrap();
            if m.is_dir() {
                v.extend(odtlacok(&e.path()));
            }
            v.push((e.path(), m.len(), m.modified().unwrap()));
        }
        v.sort();
        v
    }
    let s = Skuska::nova("citanie", Scena::Bezny);
    let pred = odtlacok(&s.u.merania);
    for co in ["prehlad", "merania", "grafy", "aktualizacie", "dennik", "nastavenia"] {
        s.strana(co);
    }
    for c in 1..=7 {
        s.ok(&format!(r#"{{"prikaz":"obnov","co":"krabicka","c":{c}}}"#));
    }
    s.ok(r#"{"prikaz":"nepouzivam","c":3}"#);
    s.ok(r#"{"prikaz":"velkost"}"#);
    let po = odtlacok(&s.u.merania);
    let ine: Vec<_> =
        po.iter().filter(|x| !pred.contains(x)).chain(pred.iter().filter(|x| !po.contains(x))).collect();
    assert!(ine.is_empty(), "{ine:?}");
}

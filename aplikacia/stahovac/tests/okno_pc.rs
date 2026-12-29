//! **Okno PC – klasická aplikácia Windows bez okna** (H486): riadenie s vrstvou PC proti skúšobnému serveru na
//! 127.0.0.1 (vymyslené tituly). Myš v obrazových bodoch ako z okna Windows (mierka monitora 1,0 aj 1,5):
//! prihlásenie formulárom, rozloženie pri troch veľkostiach a dvoch mierkach (nič sa neprekrýva, nič mimo okna),
//! prejdenie myšou len zvýrazní, klik vyberie, dvojklik otvorí detail, pravé tlačidlo ponuku, koliesko roluje
//! plynule a nezájde za koniec, ťahanie posuvníka, pole Hľadať (výber, Ctrl+A/C, Backspace), Tab, seriál po
//! dieloch, návrh → sťahovanie (tabuľka s priebehom, Otvoriť priečinok), archív stanice, nastavenia formulárom,
//! TV program. Heslo nikde na obrazovke ani v schránke.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use orchidea_stahovac::rad::{StavUlohy, stahovac_siete};
use orchidea_stahovac::riadenie::pc::{Akcia, Fokus, MysPc, Obd, Pohlad, Rol, SekciaPc, vk};
use orchidea_stahovac::riadenie::{Prostredie, Riadenie, ZiadostOkna};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::ucet::Ucet;
use skusobny::{HESLO, MENO, Odpoved, Server, T, sluzba};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn hodiny() -> i64 {
    T
}

fn priecinky(meno: &str) -> (PathBuf, PathBuf) {
    let d = std::env::temp_dir().join(format!("orchidea-pc-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let (app, videa) = (d.join("app"), d.join("videa"));
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("nastavenia.txt"), format!("priecinok={}\n", videa.display())).unwrap();
    (app, videa)
}

fn uloz_znacku(_u: &Ucet, p: &Path) -> std::io::Result<()> {
    std::fs::write(p.join("ucet-ulozeny"), b"ok")
}
fn uloz_t(_: &Path, _: &str, _: &str) -> std::io::Result<()> {
    Ok(())
}
fn nacitaj_t(_: &Path, _: &str) -> Option<String> {
    None
}
fn zmaz_t(_: &Path, _: &str) -> std::io::Result<()> {
    Ok(())
}

fn volne(_: &Path) -> Option<u64> {
    Some(123 << 30)
}

fn server() -> Server {
    let obsah: Vec<u8> = (0..150_000u32).map(|i| (i % 251) as u8).collect();
    Server::spusti(move |p, n| {
        if p.cesta == format!("/movie/{MENO}/{HESLO}/502.avi") {
            return Odpoved { stav: 200, telo: obsah.clone(), ..Odpoved::default() };
        }
        sluzba(p, n)
    })
}

fn riadenie(app: &Path, s: &Server, s_uctom: bool) -> Riadenie {
    let ucet = s_uctom.then(|| Ucet::novy(&s.adresa(), MENO, HESLO).unwrap());
    let p = Prostredie {
        priecinok: app.to_path_buf(),
        ucet,
        hodiny,
        pasmo_min: 60,
        uloz_ucet: uloz_znacku,
        stahovac: stahovac_siete(),
        vyber_priecinka: false,
        tajne: UloziskoTajnych { uloz: uloz_t, nacitaj: nacitaj_t, zmaz: zmaz_t },
        ucty: skusobny::ulozisko_uctov(),
        verejne: skusobny::bez_stranok(),
        testovaci: false,
    };
    let mut r = Riadenie::nova(p, Arc::new(|| {}));
    r.zapni_pc(Some(volne));
    r
}

/// Okno v skúške: 1280 × 720 bodov v mierke `M` (obrazové body = body × M).
struct Okno {
    r: Riadenie,
    w: f32,
    h: f32,
    m: f32,
}

impl Okno {
    fn kresli(&mut self) {
        let k = self.r.pc_kresli(self.w, self.h, self.m);
        assert_eq!(k.p.sirka, (self.w * self.m).round() as usize);
    }

    fn ciel(&self, a: &Akcia) -> Option<Obd> {
        self.r.pc().unwrap().snimka().najdi(a).map(|c| c.obd)
    }

    /// Stred cieľa v obrazových bodoch okna.
    fn bod(&mut self, a: &Akcia) -> (f32, f32) {
        self.kresli();
        let o = self.ciel(a).unwrap_or_else(|| panic!("cieľ {a:?} nie je na obrazovke"));
        ((o.x + o.w / 2.0) * self.m, (o.y + o.h / 2.0) * self.m)
    }

    fn klik(&mut self, a: &Akcia) {
        let (x, y) = self.bod(a);
        self.r.pc_mys(MysPc::Pohyb { x, y });
        self.r.pc_mys(MysPc::Stlacenie { x, y, shift: false });
        self.r.pc_mys(MysPc::Pustenie { x, y });
        self.kresli();
    }

    fn dvojklik(&mut self, a: &Akcia) {
        let (x, y) = self.bod(a);
        self.r.pc_mys(MysPc::Stlacenie { x, y, shift: false });
        self.r.pc_mys(MysPc::Pustenie { x, y });
        self.r.pc_mys(MysPc::Dvojklik { x, y });
        self.r.pc_mys(MysPc::Pustenie { x, y });
        self.kresli();
    }

    fn pis(&mut self, t: &str) {
        for c in t.chars() {
            self.r.pc_znak(c);
        }
    }

    fn klaves(&mut self, kod: u32, shift: bool, ctrl: bool) {
        self.r.pc_klaves(kod, shift, ctrl);
        self.kresli();
    }

    fn cakaj(&mut self, co: &str, f: impl Fn(&Okno) -> bool) {
        let od = Instant::now();
        loop {
            self.r.spracuj();
            self.kresli();
            if f(self) {
                return;
            }
            assert!(
                od.elapsed() < Duration::from_secs(20),
                "čakanie: {co} (obrazovka {})",
                self.r.meno_obrazovky()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn pc(&self) -> &orchidea_stahovac::riadenie::pc::Pc {
        self.r.pc().unwrap()
    }

    fn ma(&self, a: &Akcia) -> bool {
        self.ciel(a).is_some()
    }

    /// Snímka do PNG pre pozretie (len s premennou ORCHIDEA_PC_SNIMKY = priečinok).
    fn snimka(&mut self, meno: &str) {
        if let Some(d) = std::env::var_os("ORCHIDEA_PC_SNIMKY") {
            let k = self.r.pc_kresli(self.w, self.h, self.m);
            k.uloz_png(&PathBuf::from(d).join(format!("{meno}.png"))).unwrap();
        }
    }
}

fn okno(meno: &str, s: &Server, s_uctom: bool, m: f32) -> (Okno, PathBuf, PathBuf) {
    let (app, videa) = priecinky(meno);
    let r = riadenie(&app, s, s_uctom);
    let mut o = Okno { r, w: 1280.0, h: 720.0, m };
    o.kresli();
    (o, app, videa)
}

fn so_stanicami(o: &mut Okno) {
    o.cakaj("stanice", |o| o.ma(&Akcia::Polozka(1)));
}

#[test]
fn prihlasenie_formularom_a_heslo_nikde() {
    let s = server();
    let (mut o, app, _) = okno("prihlasenie", &s, false, 1.5);
    assert_eq!(o.r.meno_obrazovky(), "pridanie");
    // prvé spustenie: len formulár (bez sekcií), pole Server má fokus
    assert!(!o.ma(&Akcia::Sekcia(SekciaPc::Filmy)));
    assert_eq!(o.pc().fokus(), Fokus::Formular(0));
    o.snimka("01-prihlasenie");
    o.klik(&Akcia::Pole(0));
    o.r.pc_vloz(&s.adresa());
    o.klaves(vk::TAB, false, false);
    assert_eq!(o.pc().fokus(), Fokus::Formular(1));
    o.pis(MENO);
    o.klik(&Akcia::Pole(2));
    o.pis(HESLO);
    // heslo sa nedá skopírovať (Ctrl+A, Ctrl+C) a na obrazovke sú bodky
    o.klaves(u32::from(b'A'), false, true);
    o.klaves(u32::from(b'C'), false, true);
    assert_eq!(o.r.vezmi_ziadost(), None, "heslo nejde do schránky");
    assert_eq!(o.pc().polia_formulara(), vec![s.adresa(), MENO.to_string(), HESLO.to_string()]);
    o.klik(&Akcia::Tlacidlo(0));
    o.cakaj("stanice po prihlásení", |o| o.ma(&Akcia::Polozka(1)));
    assert!(app.join("ucet-ulozeny").exists());
    assert_eq!(o.pc().sekcia(), SekciaPc::ZivaTv);
    assert!(o.ma(&Akcia::Sekcia(SekciaPc::Nastavenia)), "panel sekcií");
    o.snimka("02-ziva-tv");
    assert!(!format!("{:?}", o.pc().snimka()).contains(HESLO));
    assert!(!format!("{:?}", o.pc()).contains(HESLO));
}

/// Žiadne dva ciele rovnakého druhu sa neprekrývajú a všetky sú v okne.
fn skontroluj_rozlozenie(o: &Okno, popis: &str) {
    let sn = o.pc().snimka();
    let okno = Obd::new(0.0, 0.0, o.w, o.h);
    for c in &sn.ciele {
        assert!(c.obd.vnutri(&okno), "{popis}: {:?} mimo okna {:?}", c.akcia, c.obd);
    }
    let druhy: [fn(&Akcia) -> bool; 4] = [
        |a| matches!(a, Akcia::Sekcia(_)),
        |a| matches!(a, Akcia::Polozka(_)),
        |a| matches!(a, Akcia::Kategoria(_)),
        |a| matches!(a, Akcia::Hladat | Akcia::Obnovit | Akcia::Ucet),
    ];
    for d in druhy {
        let v: Vec<_> = sn.ciele.iter().filter(|c| d(&c.akcia)).collect();
        for (i, a) in v.iter().enumerate() {
            for b in &v[i + 1..] {
                assert!(
                    !a.obd.prekryva(&b.obd),
                    "{popis}: {:?} {:?} × {:?} {:?}",
                    a.akcia,
                    a.obd,
                    b.akcia,
                    b.obd
                );
            }
        }
    }
}

#[test]
fn rozlozenie_pri_troch_velkostiach_a_dvoch_mierkach() {
    let s = server();
    let (mut o, _app, _) = okno("rozlozenie", &s, true, 1.0);
    so_stanicami(&mut o);
    o.klik(&Akcia::Sekcia(SekciaPc::Filmy));
    o.cakaj("filmy", |o| o.ma(&Akcia::Polozka(1)));
    let mut stlpce = Vec::new();
    for m in [1.0, 1.5] {
        for (w, h) in [(860.0, 540.0), (1280.0, 720.0), (1920.0, 1080.0)] {
            o.w = w;
            o.h = h;
            o.m = m;
            for sekcia in [SekciaPc::Filmy, SekciaPc::ZivaTv, SekciaPc::Nastavenia, SekciaPc::Stahovanie] {
                o.klik(&Akcia::Sekcia(sekcia));
                skontroluj_rozlozenie(&o, &format!("{sekcia:?} {w}×{h} @{m}"));
            }
            o.klik(&Akcia::Sekcia(SekciaPc::Filmy));
            o.snimka(&format!("03-filmy-{w}x{h}-{m}"));
            let r = o.pc().snimka().rozmiestnenie.unwrap();
            if m == 1.0 {
                stlpce.push(r.stlpcov);
            }
            // dve karty v jednom riadku vedľa seba (pri šírke aspoň 2 stĺpce)
            if r.stlpcov >= 2 {
                let (a, b) = (o.ciel(&Akcia::Polozka(0)).unwrap(), o.ciel(&Akcia::Polozka(1)).unwrap());
                assert_eq!(a.y, b.y);
                assert!(b.x > a.vpravo());
            }
        }
    }
    assert!(stlpce[0] < stlpce[1] && stlpce[1] < stlpce[2], "mriežka sa prispôsobí šírke: {stlpce:?}");
}

#[test]
fn mys_prejdenie_klik_dvojklik_ponuka_a_stiahnut() {
    let s = server();
    let (mut o, _app, _) = okno("mys", &s, true, 1.5);
    so_stanicami(&mut o);
    o.klik(&Akcia::Sekcia(SekciaPc::Filmy));
    assert_eq!(o.pc().sekcia(), SekciaPc::Filmy);
    o.cakaj("filmy", |o| o.ma(&Akcia::Polozka(1)));
    // prejdenie myšou len zvýrazní – výber sa nemení
    let (x, y) = o.bod(&Akcia::Polozka(1));
    o.r.pc_mys(MysPc::Pohyb { x, y });
    o.kresli();
    assert_eq!(o.pc().pod_mysou(), Some(&Akcia::Polozka(1)));
    assert_eq!(o.pc().vybrana(), None, "prejdenie nevyberá");
    // klik vyberie
    o.klik(&Akcia::Polozka(0));
    assert_eq!(o.pc().vybrana(), Some(0));
    assert_eq!(o.pc().pohlad(), Pohlad::Zoznam, "jeden klik detail neotvorí");
    // dvojklik otvorí detail; Stiahnuť → návrh
    o.dvojklik(&Akcia::Polozka(1));
    assert!(matches!(o.pc().pohlad(), Pohlad::Detail(_, 502)), "{:?}", o.pc().pohlad());
    o.cakaj("detail", |o| o.ma(&Akcia::StiahnutTitul));
    let prehrat = o.pc().snimka().najdi(&Akcia::Prehrat).unwrap();
    assert!(prehrat.vypnuty && prehrat.bublina.is_some(), "Prehrať je vypnuté s bublinou");
    // bublina: okno nastaví jednorazový časovač, po ňom sa ukáže; pohyb ju skryje
    let (x, y) = o.bod(&Akcia::Prehrat);
    o.r.pc_mys(MysPc::Pohyb { x, y });
    assert_eq!(o.r.pokoj_ms(), Some(600));
    assert!(!o.pc().bublina());
    o.r.pokoj();
    assert!(o.pc().bublina());
    o.snimka("04b-bublina");
    o.r.pc_mys(MysPc::Pohyb { x: 1.0, y: 1.0 });
    assert!(!o.pc().bublina());
    // klik na vypnuté Prehrať nič neurobí
    o.klik(&Akcia::Prehrat);
    assert!(matches!(o.pc().pohlad(), Pohlad::Detail(..)));
    o.snimka("04-detail-filmu");
    o.klik(&Akcia::StiahnutTitul);
    assert_eq!(o.r.navrh().len(), 1);
    assert!(o.r.hlasenie().is_some_and(|h| h.contains("návrhu")));
    assert!(o.pc().snimka().najdi(&Akcia::StiahnutTitul).unwrap().vypnuty, "tlačidlo „V návrhu“");
    // Esc = späť na mriežku
    o.klaves(vk::ESC, false, false);
    assert_eq!(o.pc().pohlad(), Pohlad::Zoznam);
    // pravé tlačidlo = kontextová ponuka; Stiahnuť film 501
    let (x, y) = o.bod(&Akcia::Polozka(0));
    o.r.pc_mys(MysPc::Prave { x, y });
    o.kresli();
    let ponuka = o.pc().ponuka().cloned().expect("ponuka");
    let j = ponuka.polozky.iter().position(|p| p.0 == "Stiahnuť").unwrap();
    assert!(ponuka.polozky.iter().any(|p| p.0 == "Kopírovať názov"));
    o.snimka("05-ponuka");
    o.klik(&Akcia::Ponuka(j));
    assert!(o.pc().ponuka().is_none());
    assert_eq!(o.r.navrh().len(), 2);
    // Kopírovať názov
    let (x, y) = o.bod(&Akcia::Polozka(0));
    o.r.pc_mys(MysPc::Prave { x, y });
    o.kresli();
    let j = o.pc().ponuka().unwrap().polozky.iter().position(|p| p.0 == "Kopírovať názov").unwrap();
    o.klik(&Akcia::Ponuka(j));
    assert_eq!(o.r.vezmi_ziadost(), Some(ZiadostOkna::Kopiruj("Prvý film".into())));
    // klik mimo ponuky ju zavrie bez akcie
    let (x, y) = o.bod(&Akcia::Polozka(1));
    o.r.pc_mys(MysPc::Prave { x, y });
    o.r.pc_mys(MysPc::Stlacenie { x: 5.0, y: 700.0, shift: false });
    o.r.pc_mys(MysPc::Pustenie { x: 5.0, y: 700.0 });
    assert!(o.pc().ponuka().is_none());
    // kurzor ruka nad kartou
    let (x, y) = o.bod(&Akcia::Polozka(0));
    o.r.pc_mys(MysPc::Pohyb { x, y });
    assert_eq!(o.r.pc_kurzor(), orchidea_stahovac::riadenie::pc::KurzorPc::Ruka);
}

#[test]
fn koliesko_roluje_plynule_a_posuvnik_sa_taha() {
    let s = server();
    let (mut o, _app, _) = okno("koliesko", &s, true, 1.0);
    o.w = 860.0;
    o.h = 540.0;
    o.klik(&Akcia::Sekcia(SekciaPc::Nastavenia));
    let oblast = *o.pc().snimka().oblasti.iter().find(|x| x.rol == Rol::Obsah).unwrap();
    assert!(oblast.obsah > oblast.obd.h, "nastavenia sa nezmestia – rolujú");
    let (x, y) = ((oblast.obd.x + 100.0) * o.m, (oblast.obd.y + 50.0) * o.m);
    o.r.pc_mys(MysPc::Koliesko { x, y, zarezy: 0.25, vodorovne: false });
    o.kresli();
    let p1 = o.pc().posun(Rol::Obsah);
    assert!(p1 > 0.0 && p1 < 48.0, "štvrť zárezu (dotyková plocha) = posun po bodoch, nie po riadku: {p1}");
    o.r.pc_mys(MysPc::Koliesko { x, y, zarezy: 1.0, vodorovne: false });
    o.kresli();
    assert!(o.pc().posun(Rol::Obsah) > p1);
    for _ in 0..100 {
        o.r.pc_mys(MysPc::Koliesko { x, y, zarezy: 1.0, vodorovne: false });
    }
    o.kresli();
    let najviac = oblast.obsah - oblast.obd.h;
    assert!((o.pc().posun(Rol::Obsah) - najviac).abs() < 0.5, "koliesko nezájde za koniec");
    for _ in 0..100 {
        o.r.pc_mys(MysPc::Koliesko { x, y, zarezy: -1.0, vodorovne: false });
    }
    o.kresli();
    assert_eq!(o.pc().posun(Rol::Obsah), 0.0);
    // ťahanie úchopu posuvníka
    let (x, y) = o.bod(&Akcia::Posuvnik(Rol::Obsah));
    o.r.pc_mys(MysPc::Stlacenie { x, y, shift: false });
    o.r.pc_mys(MysPc::Pohyb { x, y: y + 60.0 });
    o.r.pc_mys(MysPc::Pustenie { x, y: y + 60.0 });
    o.kresli();
    let p = o.pc().posun(Rol::Obsah);
    assert!(p > 60.0, "posuvník sa ťahá (obsah sa posunie viac ako myš): {p}");
    // klik do stopy pod úchopom = strana nadol
    let stopa = o.ciel(&Akcia::StopaPosuvnika(Rol::Obsah)).unwrap();
    let (x, y) = ((stopa.x + 2.0) * o.m, (stopa.dole() - 3.0) * o.m);
    o.r.pc_mys(MysPc::Stlacenie { x, y, shift: false });
    o.r.pc_mys(MysPc::Pustenie { x, y });
    o.kresli();
    assert!(o.pc().posun(Rol::Obsah) > p);
}

#[test]
fn hladanie_pole_schranka_a_tab() {
    let s = server();
    let (mut o, _app, _) = okno("hladanie", &s, true, 1.0);
    so_stanicami(&mut o);
    o.klik(&Akcia::Sekcia(SekciaPc::Filmy));
    o.cakaj("filmy", |o| o.ma(&Akcia::Polozka(1)));
    // Ctrl+F → pole Hľadať; písanie filtruje hneď
    o.klaves(u32::from(b'F'), false, true);
    assert_eq!(o.pc().fokus(), Fokus::Hladat);
    assert!(o.r.pc_pise());
    o.pis("druh");
    o.kresli();
    assert!(o.ma(&Akcia::Polozka(0)) && !o.ma(&Akcia::Polozka(1)), "len „Druhý film“");
    o.snimka("06-hladanie");
    // Shift+← vyberie, Ctrl+C skopíruje, Ctrl+A a Backspace zmaže
    o.klaves(vk::VLAVO, true, false);
    o.klaves(vk::VLAVO, true, false);
    o.klaves(u32::from(b'C'), false, true);
    assert_eq!(o.r.vezmi_ziadost(), Some(ZiadostOkna::Kopiruj("uh".into())));
    o.klaves(u32::from(b'A'), false, true);
    o.klaves(vk::BACK, false, false);
    assert!(o.pc().hladat().je_prazdne());
    o.cakaj("všetky filmy", |o| o.ma(&Akcia::Polozka(1)));
    // vloženie zo schránky (Ctrl+V – okno dá text) a Esc vymaže
    o.r.pc_vloz("prvý");
    o.kresli();
    assert!(!o.ma(&Akcia::Polozka(1)));
    o.klaves(vk::ESC, false, false);
    assert!(o.pc().hladat().je_prazdne());
    // Enter v poli: hľadanie na serveri → kategória výsledkov
    o.klik(&Akcia::Hladat);
    o.pis("film");
    o.klaves(vk::ENTER, false, false);
    assert_eq!(o.pc().kategoria(), "?vysledky");
    o.cakaj("výsledky", |o| o.ma(&Akcia::Polozka(0)));
    // Tab: od kliknutého prvku ďalej (panel sekcií, potom lišta); Shift+Tab späť
    o.klik(&Akcia::Sekcia(SekciaPc::Nastavenia));
    o.klaves(vk::TAB, false, false);
    assert_eq!(o.pc().zamerane(), Some(&Akcia::Hladat));
    assert_eq!(o.pc().fokus(), Fokus::Hladat, "Tab do poľa = písanie");
    o.klaves(vk::TAB, true, false);
    assert_eq!(o.pc().zamerane(), Some(&Akcia::Sekcia(SekciaPc::Nastavenia)));
    assert_eq!(o.pc().fokus(), Fokus::Nic);
    // Enter na zameranej sekcii ju otvorí
    o.klaves(vk::TAB, true, false);
    o.klaves(vk::ENTER, false, false);
    assert_eq!(o.pc().sekcia(), SekciaPc::Stahovanie);
}

#[test]
fn serial_diely_navrh_a_stahovanie_s_priebehom() {
    let s = server();
    let (mut o, _app, videa) = okno("serial", &s, true, 1.5);
    so_stanicami(&mut o);
    o.klik(&Akcia::Sekcia(SekciaPc::Serialy));
    o.cakaj("seriály", |o| o.ma(&Akcia::Polozka(0)));
    o.dvojklik(&Akcia::Polozka(0));
    o.cakaj("diely", |o| o.ma(&Akcia::Diel(1)));
    assert!(o.ma(&Akcia::Sezona(2)));
    assert!(o.pc().snimka().najdi(&Akcia::StiahnutVybrane).unwrap().vypnuty, "nič nevybrané");
    o.klik(&Akcia::Diel(0));
    o.klik(&Akcia::Diel(1));
    assert_eq!(o.pc().vybrane_diely(), 2);
    o.snimka("07-serial");
    o.klik(&Akcia::Sezona(2));
    assert!(o.ma(&Akcia::Diel(0)) && !o.ma(&Akcia::Diel(1)), "sezóna 2 má jeden diel");
    o.klik(&Akcia::StiahnutDiel(0));
    assert_eq!(o.r.navrh().len(), 1);
    assert!(!o.ma(&Akcia::StiahnutDiel(0)), "diel v návrhu – bez tlačidla Stiahnuť");
    o.klik(&Akcia::StiahnutVybrane);
    assert_eq!(o.r.navrh().len(), 3);
    assert_eq!(o.pc().vybrane_diely(), 0);
    // film 502 (súbor na serveri) do návrhu, potom len on do sťahovania
    o.klik(&Akcia::Sekcia(SekciaPc::Filmy));
    o.cakaj("filmy", |o| o.ma(&Akcia::Polozka(1)));
    let (x, y) = o.bod(&Akcia::Polozka(1));
    o.r.pc_mys(MysPc::Prave { x, y });
    o.kresli();
    let j = o.pc().ponuka().unwrap().polozky.iter().position(|p| p.0 == "Stiahnuť").unwrap();
    o.klik(&Akcia::Ponuka(j));
    o.klik(&Akcia::Sekcia(SekciaPc::Navrh));
    assert!(o.ma(&Akcia::NavrhStiahnut(3)));
    o.snimka("08-navrh");
    // Delete na vybranej položke = Odobrať
    o.klik(&Akcia::Polozka(0));
    o.klaves(vk::DELETE, false, false);
    assert_eq!(o.r.navrh().len(), 3);
    o.klik(&Akcia::NavrhStiahnut(2));
    assert_eq!(o.r.navrh().len(), 2);
    o.klik(&Akcia::Sekcia(SekciaPc::Stahovanie));
    o.cakaj("hotové sťahovanie", |o| o.r.rad().snimka().iter().any(|u| u.stav == StavUlohy::Hotova));
    o.klik(&Akcia::Polozka(0));
    o.snimka("09-stahovanie");
    let otvor =
        o.pc().snimka().najdi(&Akcia::Uloha(orchidea_tv::iptv::AkciaStahovania::OtvoritPriecinok)).unwrap();
    assert!(!otvor.vypnuty, "hotové – Otvoriť priečinok");
    assert!(
        o.pc().snimka().najdi(&Akcia::Uloha(orchidea_tv::iptv::AkciaStahovania::Pozastavit)).unwrap().vypnuty
    );
    o.klik(&Akcia::Uloha(orchidea_tv::iptv::AkciaStahovania::OtvoritPriecinok));
    match o.r.vezmi_ziadost() {
        Some(ZiadostOkna::UkazSubor(p)) => assert!(p.starts_with(&videa), "{}", p.display()),
        z => panic!("žiadosť {z:?}"),
    }
}

#[test]
fn archiv_stanice_oblubene_a_historia() {
    let s = Server::spusti(sluzba);
    let (mut o, _app, _) = okno("archiv", &s, true, 1.0);
    so_stanicami(&mut o);
    // hviezdička stanice → Obľúbené
    o.klik(&Akcia::OblubenaStanica(1));
    o.klik(&Akcia::Kategoria(1));
    assert_eq!(o.pc().kategoria(), orchidea_stahovac::riadenie::pc::KAT_OBLUBENE);
    assert!(o.ma(&Akcia::Polozka(0)) && !o.ma(&Akcia::Polozka(1)));
    o.klik(&Akcia::Kategoria(0));
    // dvojklik na stanicu s archívom → dni a relácie → Stiahnuť
    o.dvojklik(&Akcia::Polozka(0));
    assert_eq!(o.pc().pohlad(), Pohlad::Archiv(0));
    o.cakaj("program archívu", |o| o.ma(&Akcia::Den(3)));
    o.cakaj("relácie", |o| o.ma(&Akcia::StiahnutRelaciu(0)));
    o.snimka("10-archiv");
    o.klik(&Akcia::StiahnutRelaciu(0));
    assert_eq!(o.r.navrh().len(), 1);
    assert!(o.r.navrh()[0].zaznam.kluc().starts_with("archiv:42:"));
    assert!(!o.ma(&Akcia::StiahnutRelaciu(0)), "relácia je už v návrhu");
    o.klik(&Akcia::Den(1));
    assert!(o.ma(&Akcia::Relacia(1)), "včera dve relácie");
    o.klik(&Akcia::Spat);
    assert_eq!(o.pc().pohlad(), Pohlad::Zoznam);
    // Naposledy pozreté
    o.klik(&Akcia::Kategoria(2));
    assert!(o.ma(&Akcia::Polozka(0)));
    // stanica bez archívu: dvojklik len ohlási (prehrávanie príde neskôr)
    o.klik(&Akcia::Kategoria(0));
    o.dvojklik(&Akcia::Polozka(1));
    assert_eq!(o.pc().pohlad(), Pohlad::Zoznam);
    assert!(o.r.hlasenie().is_some_and(|h| h.contains("prehrávač")));
}

#[test]
fn nastavenia_formularom_a_tv_program() {
    let s = Server::spusti(sluzba);
    let (mut o, app, _) = okno("nastavenia", &s, true, 1.5);
    so_stanicami(&mut o);
    o.klik(&Akcia::Sekcia(SekciaPc::Nastavenia));
    o.snimka("11-nastavenia");
    // Archív – začať skôr o (voľba 7): formulár s poľom, chybná hodnota ostane, správna sa uloží
    let i = orchidea_stahovac::riadenie::udaje::VOLBY
        .iter()
        .position(|v| *v == orchidea_stahovac::riadenie::udaje::Volba::Predstih)
        .unwrap();
    o.klik(&Akcia::Nastavenie(i));
    assert_eq!(o.r.meno_obrazovky(), "zadanie");
    assert_eq!(o.pc().fokus(), Fokus::Formular(0));
    o.snimka("12-formular");
    // clona: klik mimo formulára (na sekciu v paneli) sa nikam nedostane
    o.klik(&Akcia::Sekcia(SekciaPc::Filmy));
    assert_eq!(o.pc().sekcia(), SekciaPc::Nastavenia);
    assert_eq!(o.r.meno_obrazovky(), "zadanie");
    o.klik(&Akcia::Pole(0));
    o.pis("999");
    o.klik(&Akcia::Tlacidlo(0));
    assert_eq!(o.r.meno_obrazovky(), "zadanie", "999 min sa neuloží");
    o.klik(&Akcia::Pole(0));
    o.klaves(u32::from(b'A'), false, true);
    o.pis("15");
    o.klaves(vk::ENTER, false, false);
    assert_eq!(o.r.meno_obrazovky(), "uvod");
    assert!(std::fs::read_to_string(app.join("nastavenia.txt")).unwrap().contains("15"));
    // Účty na sťahovanie: zoznam volieb → Zavrieť
    let i = orchidea_stahovac::riadenie::udaje::VOLBY
        .iter()
        .position(|v| *v == orchidea_stahovac::riadenie::udaje::Volba::UctyStahovania)
        .unwrap();
    // riadok je nižšie – koliesko
    let (x, y) = o.bod(&Akcia::Nastavenie(0));
    for _ in 0..20 {
        o.r.pc_mys(MysPc::Koliesko { x, y, zarezy: 1.0, vodorovne: false });
    }
    o.klik(&Akcia::Nastavenie(i));
    assert_eq!(o.r.meno_obrazovky(), "ucty");
    assert!(o.ma(&Akcia::Riadok(0)));
    o.klik(&Akcia::Riadok(0));
    assert_eq!(o.r.meno_obrazovky(), "pridanie_stahovania");
    assert!(o.ma(&Akcia::Pole(2)));
    o.klik(&Akcia::Tlacidlo(1));
    assert_eq!(o.r.meno_obrazovky(), "ucty");
    o.klaves(vk::ESC, false, false);
    assert_eq!(o.r.meno_obrazovky(), "uvod");
    // TV program – stĺpce staníc: predvčerom a včera z archívu, klik na odvysielanú reláciu ju dá do frontu
    o.klik(&Akcia::Sekcia(SekciaPc::TvProgram));
    assert!(o.ma(&Akcia::TvPas(4)) && o.ma(&Akcia::TvDen(-1)) && o.ma(&Akcia::OtvoritArchiv(0)));
    let bunky = |o: &Okno, st: usize| -> Vec<Akcia> {
        let v = &o.pc().snimka().ciele;
        v.iter()
            .filter(|c| matches!(c.akcia, Akcia::TvBunka(s, _) if s == st) && !c.vypnuty)
            .map(|c| c.akcia.clone())
            .collect()
    };
    o.klik(&Akcia::TvDen(-1));
    let od = Instant::now();
    let druha = |o: &Okno| o.pc().snimka().ciele.iter().any(|c| matches!(c.akcia, Akcia::TvBunka(1, _)));
    while bunky(&o, 0).len() < 2 || !druha(&o) {
        assert!(od.elapsed() < Duration::from_secs(20), "program v stĺpcoch");
        o.r.spracuj();
        o.kresli();
        std::thread::sleep(Duration::from_millis(10));
    }
    o.snimka("13-tv-program-stlpce");
    // druhá stanica nemá archív – jej relácie sú vidieť, stiahnuť sa nedajú (dôvod v bubline)
    assert!(bunky(&o, 1).is_empty());
    let c = o.pc().snimka().ciele.iter().find(|c| matches!(c.akcia, Akcia::TvBunka(1, _))).unwrap().clone();
    assert!(c.vypnuty && c.bublina.as_deref().is_some_and(|b| b.contains("nemá archív")), "{c:?}");
    let v = bunky(&o, 0);
    let (pred, vo_fronte) = (o.r.rad().snimka().len(), o.r.navrh().len());
    o.klik(&v[0]);
    assert_eq!(o.r.rad().snimka().len(), pred, "klik ešte nesťahuje");
    assert_eq!(o.r.navrh().len(), vo_fronte + 1, "jeden klik = vo fronte Na stiahnutie");
    o.klik(&v[0]);
    assert_eq!(o.r.navrh().len(), vo_fronte, "druhý klik ju odoberie");
    assert!(o.r.oznacene().relacie().is_empty(), "označenie po odobratí nezostane");
    // pravé tlačidlo: ponuka druhej relácie, výber stôp ju dá do Na stiahnutie
    let (x, y) = o.bod(&v[1]);
    o.r.pc_mys(MysPc::Prave { x, y });
    o.kresli();
    let p: Vec<String> = o.pc().ponuka().unwrap().polozky.iter().map(|x| x.0.clone()).collect();
    assert_eq!(p, ["Stiahnuť", "Vybrať stopy a stiahnuť …", "Otvoriť archív stanice", "Kopírovať názov"]);
    o.klik(&Akcia::Ponuka(1));
    assert_eq!(o.pc().sekcia(), SekciaPc::Navrh);
    // koliesko roluje program, posun prežije zmenu dňa späť na dnes (skok na časť dňa)
    o.klik(&Akcia::Sekcia(SekciaPc::TvProgram));
    let ob = *o.pc().snimka().oblasti.iter().find(|x| x.rol == Rol::TvProgram).unwrap();
    assert!(!ob.vodorovne && ob.obsah > 0.0);
    assert!(o.pc().posun(Rol::TvProgram) <= (ob.obsah - ob.obd.h).max(0.0) + 0.01);
    // deň mimo programu: žiadne relácie, nič nespadne; najstarší deň je 30 dní dozadu
    o.klik(&Akcia::TvDen(-3));
    assert!(bunky(&o, 0).is_empty());
    for _ in 0..40 {
        let naj = o.pc().snimka().ciele.iter().filter_map(|c| match c.akcia {
            Akcia::TvDen(d) => Some(d),
            _ => None,
        });
        let naj = naj.min().unwrap();
        o.klik(&Akcia::TvDen(naj));
    }
    assert!(o.ma(&Akcia::TvDen(-30)) && !o.ma(&Akcia::TvDen(-31)) && o.ma(&Akcia::TvDen(0)));
    // história programu je na disku podľa mena stanice, bez adresy a účtu
    let h = std::fs::read_dir(app.join("historia-programu/s-stanica-s-archivom")).unwrap();
    let t = std::fs::read_to_string(h.flatten().next().unwrap().path()).unwrap();
    assert!(t.contains("Neskorá relácia") && !t.contains(HESLO) && !t.contains(MENO));
}

/// Program vymyslenej stanice `id` na dni `od` až `po` (posun od dnes): každá stanica má iné dĺžky relácií.
fn program_stanice(id: u64, od: i64, po: i64) -> String {
    const NAZVY: [&str; 9] = [
        "Ranné noviny",
        "Lipka a Javor",
        "Vymyslený film o veľmi dlhej ceste cez tri pohoria a jednu rieku",
        "Kvetinárstvo",
        "Počasie",
        "Výprava za orchideami",
        "Večer s Brezou",
        "Skúšobný zápas",
        "Nočná linka",
    ];
    let dnes = skusobny::den(2026, 12, 26) - 3600;
    let mut v = Vec::new();
    let (mut t, mut i) = (dnes + od * 86_400, id as usize);
    while t < dnes + (po + 1) * 86_400 {
        let min = [25, 50, 110, 45, 10, 60, 75, 120, 90][(i * 7 + id as usize) % 9] as i64;
        v.push(format!(
            r#"{{"title":"{}","start_timestamp":"{t}","stop_timestamp":"{}","has_archive":1}}"#,
            NAZVY[i % 9],
            t + min * 60
        ));
        t += min * 60;
        i += 1;
    }
    format!(r#"{{"epg_listings":[{}]}}"#, v.join(","))
}

fn velka_sluzba(dni_dozadu: i64) -> Server {
    Server::spusti(move |p, n| match p.akcia() {
        Some("get_live_streams") => {
            let v: Vec<String> = (0..60)
                .map(|i| {
                    let dni = [7, 5, 30, 0][i % 4];
                    format!(
                        r#"{{"stream_id":{},"name":"Stanica {}","tv_archive":{},"tv_archive_duration":{dni}}}"#,
                        100 + i,
                        i + 1,
                        u8::from(dni > 0)
                    )
                })
                .collect();
            Odpoved::json(&format!("[{}]", v.join(",")))
        }
        Some("get_simple_data_table") => {
            let id = p.otazka["stream_id"].parse().unwrap();
            Odpoved::json(&program_stanice(id, -dni_dozadu, 1))
        }
        _ => sluzba(p, n),
    })
}

/// Čaká, kým program majú všetky viditeľné stanice.
fn dockaj_program(o: &mut Okno) {
    let od = Instant::now();
    loop {
        o.r.spracuj();
        o.kresli();
        let v = o.pc().snimka();
        let stanic = v.tv_program.len();
        let s_programom: std::collections::HashSet<usize> = v
            .ciele
            .iter()
            .filter_map(|c| if let Akcia::TvBunka(s, _) = c.akcia { Some(s) } else { None })
            .collect();
        if stanic > 0 && s_programom.len() >= stanic {
            return;
        }
        assert!(od.elapsed() < Duration::from_secs(20), "program {} z {stanic} staníc", s_programom.len());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn tv_program_v_stlpcoch_historia_a_setrnost() {
    let s = velka_sluzba(6);
    let (mut o, app, _) = okno("stlpce", &s, true, 1.0);
    o.w = 1600.0;
    o.h = 900.0;
    so_stanicami(&mut o);
    o.klik(&Akcia::Sekcia(SekciaPc::TvProgram));
    dockaj_program(&mut o);
    o.snimka("14-tv-program-dnes");
    let stlpcov = o.pc().snimka().tv_program.len();
    assert!((4..=6).contains(&stlpcov), "{stlpcov} staníc vedľa seba");
    // dnes sa otvorí na „práve beží“ a každý pás začína na všetkých staniciach rovnako vysoko
    let pasy = o.pc().snimka().tv_pasy.clone();
    let teraz = pasy.iter().find(|p| p.pas == 4).unwrap();
    assert!((o.pc().posun(Rol::TvProgram) - teraz.od).abs() < 0.5);
    let bunky = |o: &Okno| -> Vec<(usize, i64, Obd)> {
        let v = &o.pc().snimka().ciele;
        v.iter()
            .filter_map(|c| if let Akcia::TvBunka(s, od) = c.akcia { Some((s, od, c.obd)) } else { None })
            .collect()
    };
    let bezi: Vec<f32> = (0..stlpcov)
        .map(|st| bunky(&o).iter().filter(|b| b.0 == st).map(|b| b.2.y).fold(f32::MAX, f32::min))
        .collect();
    assert!(bezi.iter().all(|y| (y - bezi[0]).abs() < 0.5), "{bezi:?}");
    // bunky jednej stanice sa neprekrývajú a sú v poradí času
    for st in 0..stlpcov {
        let v: Vec<_> = bunky(&o).into_iter().filter(|b| b.0 == st).collect();
        assert!(v.windows(2).all(|w| w[0].1 < w[1].1 && !w[0].2.prekryva(&w[1].2)), "stanica {st}");
    }
    // servera sa pýta len na stanice, ktoré je vidieť, na každú raz
    let otazky =
        |s: &Server| s.poziadavky().iter().filter(|p| p.akcia() == Some("get_simple_data_table")).count();
    assert_eq!(otazky(&s), stlpcov);
    // posun nadol a potom na iné stanice: ostane pri tom istom páse
    let ob = *o.pc().snimka().oblasti.iter().find(|x| x.rol == Rol::TvProgram).unwrap();
    let (x, y) = (ob.obd.x + 80.0, ob.obd.y + 200.0);
    o.r.pc_mys(MysPc::Koliesko { x, y, zarezy: 4.0, vodorovne: false });
    o.kresli();
    let pas = |o: &Okno| {
        let p = o.pc().posun(Rol::TvProgram);
        o.pc().snimka().tv_pasy.iter().rev().find(|x| x.od <= p).unwrap().pas
    };
    let pred = pas(&o);
    assert!(pred > 4, "po posune nadol");
    o.r.pc_mys(MysPc::Koliesko { x, y, zarezy: 6.0, vodorovne: true });
    dockaj_program(&mut o);
    assert!(o.pc().posun(Rol::TvStanice) > 0.0);
    assert_eq!(pas(&o), pred, "posun na iné stanice nemení časť dňa");
    o.snimka("15-tv-program-ine-stanice");
    // pred piatimi dňami: stanica s 5-dňovým archívom starú reláciu už nedá, s 30-dňovým áno
    o.r.pc_mys(MysPc::Koliesko { x, y, zarezy: -60.0, vodorovne: true });
    for d in [-3, -6] {
        o.kresli();
        o.klik(&Akcia::TvDen(d));
    }
    dockaj_program(&mut o);
    o.snimka("16-tv-program-pred-siestimi-dnami");
    let vypnute = |o: &Okno, st: usize| {
        let v = &o.pc().snimka().ciele;
        v.iter().filter(|c| matches!(c.akcia, Akcia::TvBunka(s, _) if s == st)).all(|c| c.vypnuty)
    };
    assert!(vypnute(&o, 1) && !vypnute(&o, 2) && vypnute(&o, 3));
    // hľadanie zúži stĺpce staníc a ostane v TV programe
    o.klik(&Akcia::Hladat);
    o.pis("stanica 17");
    o.kresli();
    assert_eq!((o.pc().sekcia(), o.pc().snimka().tv_program.len()), (SekciaPc::TvProgram, 1));
    drop(o);
    // o dva dni server pošle už len včerajšok – starší program je z disku
    let s2 = velka_sluzba(1);
    let _ = std::fs::remove_dir_all(app.join("pamat"));
    let mut o = Okno { r: riadenie(&app, &s2, true), w: 1600.0, h: 900.0, m: 1.0 };
    so_stanicami(&mut o);
    o.klik(&Akcia::Sekcia(SekciaPc::TvProgram));
    dockaj_program(&mut o);
    o.klik(&Akcia::TvDen(-3));
    o.klik(&Akcia::TvDen(-6));
    assert!(bunky(&o).iter().any(|b| b.0 == 2), "deň, ktorý server už nedáva");
}

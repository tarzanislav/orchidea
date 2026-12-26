//! **H462 – skúšky robota na meranie:** celý typický deň proti zjednodušenému Domovu a Kinovni (model ponuky
//! z `tv/src/s3` – ľavé menu, náhľad, panel filtrov, detail, film) a simulovanému serveru, ktorý ráta požiadavky
//! podľa druhu. Počty sú odhad **\[H\]** (model Kinovne, nie skutočná relácia) – skutočné čísla dá krabička
//! (`S3_POZIADAVKY_DEN`).

use super::*;
use crate::hyfa::Vystup;

/// Položky ľavého menu S3 (ako `POLOZKY_MENU` + dva stále tematické zoznamy a prepínač).
const MENU: [&str; 13] = [
    "Domov",
    "Filmy",
    "Serialy",
    "MojeZoznamy",
    "Oblubene",
    "NahodnyVyber",
    "FiltreNahodneho",
    "Hladat",
    "Tematicky(0)",
    "Tematicky(1)",
    "Nastavenia",
    "Odhlasit",
    "prepinac",
];
const S_NAHLADOM: [&str; 7] =
    ["Domov", "Filmy", "Serialy", "MojeZoznamy", "Oblubene", "NahodnyVyber", "Tematicky(0)"];

/// Počty požiadaviek simulovaného servera.
#[derive(Debug, Default, Clone, Copy)]
struct Server {
    zoznam: u32,
    hladanie: u32,
    detail: u32,
    plagat: u32,
    prehravanie: u32,
    ine: u32,
}

impl Server {
    fn items(&self) -> u32 {
        self.zoznam + self.hladanie + self.detail
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Obsah {
    Domov,
    Kniznica,
    Nahodny,
    Hladat,
    Tematicky,
}

/// Zjednodušený Domov a Kinovňa.
struct Kinovna {
    s3: bool,
    menu: Option<usize>,
    aktivna: usize,
    obsah: Obsah,
    stlpec: usize,
    panel: Option<(usize, Option<usize>)>,
    detail: bool,
    /// film: koniec (ms) a či je to epizóda
    film: Option<(u64, bool)>,
    pauza: bool,
    zaner: Vec<usize>,
    nebezpecne: Vec<String>,
    server: Server,
    /// odpovedá detail? (skúška zlyhania)
    detail_ide: bool,
    otvoreni_detailu: u32,
}

impl Kinovna {
    fn nova() -> Kinovna {
        Kinovna {
            s3: false,
            menu: None,
            aktivna: 0,
            obsah: Obsah::Domov,
            stlpec: 0,
            panel: None,
            detail: false,
            film: None,
            pauza: false,
            zaner: Vec::new(),
            nebezpecne: Vec::new(),
            server: Server::default(),
            detail_ide: true,
            otvoreni_detailu: 0,
        }
    }

    fn zavri_s3(&mut self, out: &mut Vec<String>) {
        if self.s3 {
            self.s3 = false;
            self.menu = None;
            self.detail = false;
            self.panel = None;
            out.push("TV S3: zatvorené".into());
        }
    }

    fn koniec_filmu(&mut self, out: &mut Vec<String>) {
        if self.film.take().is_some() {
            out.push("PREHRAVANIE 0".into());
        }
    }

    /// Dávka klávesov robota (jeden krok KLÍČA) → riadky Domova.
    fn klavesy(&mut self, kl: &[Kluc], teraz: u64) -> Vec<String> {
        let mut out = Vec::new();
        let mut pohyb_menu = false;
        let mut cislice: Vec<u8> = Vec::new();
        for &k in kl {
            if let Some((koniec, _)) = self.film {
                match k {
                    Kluc::Stop => {
                        self.film = Some((teraz.min(koniec), false));
                        self.koniec_filmu(&mut out);
                    }
                    Kluc::Domov => {
                        self.koniec_filmu(&mut out);
                        self.zavri_s3(&mut out);
                    }
                    Kluc::Ok => self.pauza = !self.pauza,
                    Kluc::Vpravo | Kluc::Vlavo => self.server.prehravanie += 1,
                    _ => {}
                }
                continue;
            }
            if !self.s3 {
                match k {
                    Kluc::Spat => out.push("TV Domov: kláves Späť na MedialnyServer(1) – bez pohybu".into()),
                    Kluc::Ok => {
                        self.s3 = true;
                        self.obsah = Obsah::Domov;
                        self.aktivna = 0;
                        self.stlpec = 0;
                        self.server.ine += 1; // /home
                        self.server.plagat += 14;
                        out.push("TV S3: otvorenie z pamäte 12 ms".into());
                    }
                    _ => {}
                }
                continue;
            }
            match k {
                Kluc::Domov => self.zavri_s3(&mut out),
                Kluc::Cislica(d) => cislice.push(d),
                _ if self.detail => match k {
                    Kluc::Spat => self.detail = false,
                    Kluc::Ok => {
                        self.server.prehravanie += 1; // plán
                        out.push("TV S3: prehrať – žiadam plán".into());
                        out.push("PREHRAVANIE 1".into());
                        let epizoda = self.obsah == Obsah::Kniznica && self.aktivna == 2;
                        let dlzka = if epizoda { 45 } else { 100 };
                        self.film = Some((teraz + dlzka * 60_000, epizoda));
                    }
                    _ => {}
                },
                _ if self.panel.is_some() => {
                    let Some((r, o)) = self.panel else { continue };
                    match (o, k) {
                        (None, Kluc::Dole) => self.panel = Some(((r + 1).min(7), None)),
                        (None, Kluc::Hore) => self.panel = Some((r.saturating_sub(1), None)),
                        (None, Kluc::Ok) if r == 7 => {
                            self.panel = None;
                            self.navrhy(&mut out);
                        }
                        (None, Kluc::Ok) => {
                            self.server.ine += 1; // žánre
                            self.panel = Some((r, Some(0)));
                        }
                        (None, Kluc::Spat | Kluc::Vlavo) => self.panel = None,
                        (Some(i), Kluc::Dole) => self.panel = Some((r, Some((i + 1).min(20)))),
                        (Some(i), Kluc::Hore) => self.panel = Some((r, Some(i.saturating_sub(1)))),
                        (Some(0), Kluc::Ok) => self.zaner.clear(),
                        (Some(i), Kluc::Ok) => self.zaner.push(i),
                        (Some(_), Kluc::Spat | Kluc::Vlavo) => self.panel = Some((r, None)),
                        _ => {}
                    }
                }
                _ if self.menu.is_some() => {
                    let i = self.menu.unwrap_or(0);
                    match k {
                        Kluc::Dole => {
                            self.menu = Some((i + 1).min(MENU.len() - 1));
                            pohyb_menu = true;
                        }
                        Kluc::Hore => {
                            self.menu = Some(i.saturating_sub(1));
                            pohyb_menu = true;
                        }
                        Kluc::Vpravo => {
                            self.menu = None;
                            self.stlpec = 0;
                        }
                        Kluc::Ok => match MENU[i] {
                            "Hladat" => {
                                self.aktivna = i;
                                self.obsah = Obsah::Hladat;
                                self.menu = None;
                                out.push("S3: panel – Hladat".into());
                            }
                            "NahodnyVyber" => self.navrhy(&mut out),
                            "FiltreNahodneho" if self.obsah == Obsah::Nahodny => {
                                self.menu = None;
                                self.panel = Some((0, None));
                            }
                            m @ ("Nastavenia" | "Odhlasit" | "prepinac") => self.nebezpecne.push(m.into()),
                            _ => self.menu = None,
                        },
                        _ => {}
                    }
                }
                Kluc::Vlavo if self.stlpec == 0 => self.menu = Some(self.aktivna),
                Kluc::Vlavo => self.stlpec -= 1,
                Kluc::Vpravo => {
                    self.stlpec += 1;
                    if self.stlpec >= 7 {
                        self.server.plagat += 1;
                    }
                }
                Kluc::Dole => self.server.plagat += 7,
                Kluc::Ok => {
                    self.otvoreni_detailu += 1;
                    if self.detail_ide {
                        self.detail = true;
                        self.server.detail += 1;
                        self.server.plagat += 1;
                        out.push("S3: detail z pamäte (vek 5 s) · 3 ms".into());
                    }
                }
                _ => {}
            }
        }
        if !cislice.is_empty() && self.obsah == Obsah::Hladat {
            // hľadanie po pauze písania (každé písmeno robota je samostatná dávka)
            self.server.hladanie += 1;
            self.server.plagat += 6;
        }
        if pohyb_menu
            && let Some(i) = self.menu
            && (S_NAHLADOM.contains(&MENU[i]) || MENU[i].starts_with("Tematicky"))
        {
            out.push(format!("S3: náhľad menu – {}", MENU[i]));
            self.aktivna = i;
            match MENU[i] {
                "Filmy" | "Serialy" => {
                    self.obsah = Obsah::Kniznica;
                    self.server.zoznam += 1; // overenie prvej strany zo servera na pozadí
                    self.server.plagat += 14;
                }
                "NahodnyVyber" => {
                    self.obsah = Obsah::Nahodny;
                    self.server.zoznam += 1;
                }
                m if m.starts_with("Tematicky") => {
                    self.obsah = Obsah::Tematicky;
                    self.server.ine += 1;
                    self.server.plagat += 14;
                }
                _ => self.obsah = Obsah::Domov,
            }
        }
        out
    }

    fn navrhy(&mut self, out: &mut Vec<String>) {
        self.obsah = Obsah::Nahodny;
        self.server.zoznam += 1;
        self.server.plagat += 6;
        out.push("S3: náhodný výber – z 40 titulov".into());
    }

    /// Čas: film dobehol (epizóda → ďalší diel o 5 s).
    fn tik(&mut self, teraz: u64) -> Vec<String> {
        let mut out = Vec::new();
        if let Some((koniec, epizoda)) = self.film
            && teraz >= koniec
        {
            self.koniec_filmu(&mut out);
            if epizoda {
                self.server.detail += 1; // /children
                self.server.prehravanie += 1;
                out.push("PREHRAVANIE 1".into());
                self.film = Some((teraz + 45 * 60_000, true));
            }
        }
        out
    }
}

/// Celý deň: robot + model; vráti (riadky robota, model, klávesy robota).
fn den(
    rozvrh_text: &str,
    zasah: impl Fn(u64) -> Option<(&'static str, bool)>,
    kinovna: Kinovna,
) -> (Vec<String>, Kinovna, Vec<Kluc>) {
    const DEN: i64 = 20_448; // 26. 12. 2025 (len číslo dňa – striedanie pojmov)
    let mut s = Stroj::novy(rozvrh(rozvrh_text));
    let mut k = kinovna;
    let mut riadky = Vec::new();
    let mut klavesy = Vec::new();
    let mut teraz: u64 = 0;
    let mut dalsi_stav = 0;
    let koniec = 24 * 3_600_000;
    while teraz < koniec {
        if teraz >= dalsi_stav {
            dalsi_stav = teraz + 4_000;
            let (smie, dovod) = match zasah(teraz) {
                Some((d, _)) => (false, d),
                None => (true, "-"),
            };
            let st = crate::hyfa::Stav {
                smie,
                dovod: dovod.into(),
                teplota: Some(55.0),
                film: k.film.is_some(),
                obraz: true,
                minuta_dna: Some((teraz / 60_000) as u32 % 1440),
                okno: None,
                okno_druh: "domacnosti".into(),
            };
            s.vstup(&st.riadok(), teraz);
        }
        for r in k.tik(teraz) {
            s.vstup(&format!("DOMOV {r}"), teraz);
        }
        s.tik(teraz, Some(DEN));
        let mut davka = Vec::new();
        for v in s.vezmi() {
            match v {
                Vystup::Kluc(kl) => {
                    // brána KLÍČA: pri zatvorenej pustí len Stop a Domov (nie pri človeku)
                    let smie_stop = zasah(teraz).is_none_or(|(_, stop)| stop);
                    if zasah(teraz).is_none() || (smie_stop && kl.zastavuje()) {
                        davka.push(kl);
                    }
                }
                Vystup::Riadok(r) => {
                    riadky.push(format!("{:02}:{:02} {r}", teraz / 3_600_000, teraz / 60_000 % 60))
                }
            }
        }
        if !davka.is_empty() {
            klavesy.extend(davka.iter().copied());
            for r in k.klavesy(&davka, teraz) {
                s.vstup(&format!("DOMOV {r}"), teraz + 50);
            }
        }
        let t = s.termin(teraz).min(dalsi_stav).max(teraz + 50);
        teraz = t;
    }
    (riadky, k, klavesy)
}

fn pocet(riadky: &[String], co: &str) -> usize {
    riadky.iter().filter(|r| r.contains(co)).count()
}

#[test]
fn rozvrh_zo_suboru() {
    assert_eq!(rozvrh(""), PREDVOLENY_ROZVRH);
    assert_eq!(rozvrh("7:30,10:00,15:00,18:30"), PREDVOLENY_ROZVRH);
    assert_eq!(rozvrh("8:00,-,16:15,25:00"), [Some(480), None, Some(975), None]);
}

#[test]
fn t9_pojmy_bez_rovnakej_cislice_za_sebou() {
    assert_eq!(t9('a'), Some((2, 1)));
    assert_eq!(t9('s'), Some((7, 4)));
    assert_eq!(t9('z'), Some((9, 4)));
    for p in scenar::POJMY {
        assert!((4..=6).contains(&p.len()), "{p}");
        let c: Vec<u8> = p.chars().map(|c| t9(c).expect("písmeno").0).collect();
        assert!(c.windows(2).all(|w| w[0] != w[1]), "{p}: {c:?}");
    }
}

/// Celý typický deň: všetky bloky a úkony prejdú, nikdy nebezpečná položka ani Ponuka, počty v rozumnom rozmedzí.
#[test]
fn cely_typicky_den_proti_simulovanemu_serveru() {
    let (r, k, klavesy) = den("", |_| None, Kinovna::nova());
    for b in BLOKY {
        assert_eq!(pocet(&r, &format!("ROBOT_MERANIE blok={b} zaciatok")), 1, "{b}: {r:#?}");
        assert_eq!(pocet(&r, &format!("ROBOT_MERANIE blok={b} koniec")), 1, "{b}: {r:#?}");
    }
    let ok = pocet(&r, "vysledok=ok min=");
    assert_eq!(pocet(&r, "vysledok=vynechane"), 0, "{r:#?}");
    assert_eq!(ok, 10, "{r:#?}");
    assert!(k.nebezpecne.is_empty(), "{:?}", k.nebezpecne);
    assert!(k.zaner.is_empty(), "žáner späť na Všetky: {:?}", k.zaner);
    assert!(!k.s3, "deň končí na Domove");
    // filmy: pokračovať 1, epizóda + ďalší diel 1, rozprávka 1, večer 3 + 1 + 1 + 1
    assert_eq!(pocet(&r, "HYFA film zaciatok"), 9, "{r:#?}");
    assert!(pocet(&r, "posun_vpred") >= 3 && pocet(&r, "pauza t=") == 1, "{r:#?}");
    // ľudské tempo: kláves robota najviac ~600 za deň (menu po dávkach)
    assert!(klavesy.len() < 700, "{}", klavesy.len());
    let s = k.server;
    eprintln!("[H] simulovaný typický deň: {s:?}, /items spolu {}", s.items());
    assert!((10..=80).contains(&s.items()), "{s:?}");
    assert!(s.hladanie >= 4 && s.detail >= 10, "{s:?}");
}

/// Teplo: núdza uprostred filmu – robot film zastaví (Stop, Domov) a úkon vynechá; ďalší úkon po chladnutí.
#[test]
fn nudza_zastavi_film_a_ukon_vynecha() {
    // 19:30–19:50 núdza (večer, tretí film prvého úkonu)
    let nudza = |t: u64| (70_200_000..71_400_000).contains(&t).then_some(("nudza", true));
    let (r, k, _) = den("-,-,-,18:30", nudza, Kinovna::nova());
    assert!(pocet(&r, "vysledok=prerusene dovod=nudza") == 1, "{r:#?}");
    assert!(pocet(&r, "film vysledok=prerusene_nudza") == 1, "{r:#?}");
    assert!(pocet(&r, "ukon=hladanie krok=0 vysledok=zaciatok") == 1, "ďalší úkon po chladnutí: {r:#?}");
    assert!(k.nebezpecne.is_empty());
}

/// Človek: brána zatvorená (30 min) – robot nič nestlačí, úkon vynechá, potom pokračuje ďalším.
#[test]
fn clovek_ma_prednost() {
    let clovek = |t: u64| (36_600_000..38_000_000).contains(&t).then_some(("clovek", false));
    let (r, _, _) = den("-,10:00,-,-", clovek, Kinovna::nova());
    assert_eq!(pocet(&r, "vysledok=prerusene dovod=clovek"), 1, "{r:#?}");
    assert!(pocet(&r, "ROBOT_MERANIE blok=dopoludnie koniec") == 1, "{r:#?}");
}

/// Detail neodpovedá – úkon sa vynechá bez opakovania (žiadne OK v slučke), deň ide ďalej.
#[test]
fn chyba_bez_opakovania() {
    let mut k = Kinovna::nova();
    k.detail_ide = false;
    let (r, k, _) = den("", |_| None, k);
    // úkony s detailom sa vynechajú hneď pri prvom detaile (každý najviac 1 pokus)
    assert!(pocet(&r, "dovod=bez_odozvy_Detail") >= 5, "{r:#?}");
    assert!(k.otvoreni_detailu <= 9, "bez opakovania: {}", k.otvoreni_detailu);
    assert_eq!(k.server.detail, 0);
}

/// Reštart procesu: hotové bloky z `/run` – blok sa v ten deň nezopakuje.
#[test]
fn restart_nezopakuje_blok() {
    let mut s = Stroj::novy(PREDVOLENY_ROZVRH);
    s.nacitaj_hotove("20448 0\n20448 3\n");
    assert_eq!(s.hotove_text(), "20448 0\n20448 3\n");
    let st = crate::hyfa::Stav { smie: true, minuta_dna: Some(1115), ..Default::default() };
    s.vstup(&st.riadok(), 1);
    s.tik(2, Some(20_448));
    assert!(!s.vezmi().iter().any(|v| matches!(v, Vystup::Riadok(r) if r.contains("zaciatok"))));
    // ďalší deň áno
    s.tik(3, Some(20_449));
    assert!(s.vezmi().iter().any(|v| matches!(v, Vystup::Riadok(r) if r.contains("blok=vecer zaciatok"))));
}

/// Brána merania: okno domácnosti ani pokyn zberača robota nezastavia; človek, teplo a Domov áno.
#[test]
fn brana_merania_ako_clovek() {
    let s = StavKlica {
        domov_bezi: true,
        film: false,
        obraz_zapnuty: false,
        nudza: false,
        teplota: Some(60.0),
        miestne_s: Some(19 * 3600),
        aktualizacia: false,
        gigabit: false,
        sledovanie: false,
        s3_priprava: false,
    };
    assert_eq!(brana(&s, None), (true, "-", true));
    assert_eq!(brana(&s, Some(Duration::from_secs(60))).1, "clovek");
    assert_eq!(brana(&StavKlica { nudza: true, ..s }, None), (false, "nudza", true));
    assert_eq!(brana(&StavKlica { domov_bezi: false, ..s }, None).1, "domov");
}

/// Režim: `robot_meranie=ano` = plná Hýfa aj bez obrazu; pri obraze u používateľa nikdy.
#[test]
fn rezim_merania() {
    use sklenik_korene::hyfa::RezimHyfy as R;
    let mut n = sklenik_karta::NastavenieZariadenia { robot_meranie: Some(true), ..Default::default() };
    assert_eq!(rezim(Some(&n), None, true, false), (R::Plna, "robot_meranie"));
    assert!(argument().is_some_and(|a| a == "--meranie=predvolene"));
    n.robot_rozvrh = Some("8:00".into());
    rezim(Some(&n), None, true, false);
    assert_eq!(argument().as_deref(), Some("--meranie=8:00"));
    n.uplatni_rezim_pouzivatela();
    n.pouzivatel = true;
    n.uplatni_rezim_pouzivatela();
    assert_ne!(rezim(Some(&n), None, true, true).1, "robot_meranie");
    assert!(argument().is_none());
}

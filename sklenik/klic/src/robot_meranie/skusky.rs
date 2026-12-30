//! **H462 – skúšky robota na meranie:** celý typický deň (bloky, pohotovosti, reštart o 4:00, nočná pohotovosť)
//! proti zjednodušenému Domovu a Kinovni a simulovanému serveru, ktorý ráta požiadavky podľa druhu. Model ponuky
//! podľa `tv/src/s3` (ľavé menu s tematickými zoznamami, rady domova Kinovne podľa id, mriežka, panel filtrov
//! náhodného výberu, detail s dĺžkou) a stav obrazovky v tom istom tvare, ako ho píše proces TV
//! (`s3/robot_obrazovka.rs`). Počty sú odhad **\[H\]** – skutočné čísla dá krabička (`S3_POZIADAVKY_DEN`).

use super::*;
use crate::hyfa::Vystup;

const MENU: [&str; 14] = [
    "Domov",
    "Filmy",
    "Serialy",
    "MojeZoznamy",
    "Oblubene",
    "NahodnyVyber",
    "FiltreNahodneho",
    "Hladat",
    "Tematicky:vianocefilmy",
    "Tematicky:zlatyfondczsk",
    "Tematicky:rozpravkycspohadkyenfairytales",
    "Nastavenia",
    "Odhlasit",
    "prepinac",
];
const S_NAHLADOM: [&str; 6] = ["Domov", "Filmy", "Serialy", "MojeZoznamy", "Oblubene", "NahodnyVyber"];
const V_RADE: usize = 20;
const VIDITELNYCH: usize = 7;
const STLPCOV: usize = 7;
const RADOV: usize = 2;
const ZANROV: usize = 13;
const DLZKA_FILMU: u64 = 100;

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
    fn spolu(&self) -> u32 {
        self.zoznam + self.hladanie + self.detail + self.plagat + self.prehravanie + self.ine
    }
    fn items(&self) -> u32 {
        self.zoznam + self.hladanie + self.detail
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Obr {
    Domov { rad: usize, stlpec: usize },
    Kniznica { zalozka: &'static str, nahodny: bool, zona: (char, usize), poloziek: usize },
    Tematicky(usize),
}

/// Zjednodušený KLÍČ (ponuka vypnutia, pohotovosť), Domov a Kinovňa.
struct Model {
    pohotovost: bool,
    ponuka: Option<usize>,
    restartov: u32,
    s3: bool,
    obr: Obr,
    menu: Option<usize>,
    aktivna: usize,
    panel: Option<(usize, Option<usize>)>,
    detail: Option<Obr>,
    film: Option<(u64, bool)>,
    zaner: Vec<usize>,
    rady: Vec<&'static str>,
    nebezpecne: Vec<String>,
    otvorene_tematicke: Vec<&'static str>,
    server: Server,
    v_pohotovosti: Server,
    detail_ide: bool,
    ok_na_kartu: u32,
}

impl Model {
    fn novy() -> Model {
        Model {
            pohotovost: false,
            ponuka: None,
            restartov: 0,
            s3: false,
            obr: Obr::Domov { rad: 0, stlpec: 0 },
            menu: None,
            aktivna: 0,
            panel: None,
            detail: None,
            film: None,
            zaner: Vec::new(),
            rady: vec!["core.continue", "x.sezonne", "core.latest_movies"],
            nebezpecne: Vec::new(),
            otvorene_tematicke: Vec::new(),
            server: Server::default(),
            v_pohotovosti: Server::default(),
            detail_ide: true,
            ok_na_kartu: 0,
        }
    }

    fn stav_obrazovky(&self) -> String {
        let mut t = "s3-obrazovka-1\n".to_string();
        if !self.s3 {
            return t + "obrazovka=zatvorene\n";
        }
        t += &format!("menu={}\nmenu_polozky={}\n", u8::from(self.menu.is_some()), MENU.join(","));
        t += &format!("menu_zamerana={}\n", self.menu.map_or("-".into(), |i| i.to_string()));
        if self.detail.is_some() {
            return t + &format!("obrazovka=detail\ndetail_min={DLZKA_FILMU}\nzostava_min=-\n");
        }
        match &self.obr {
            Obr::Domov { rad, stlpec } => {
                t += &format!(
                    "obrazovka=domov\nrady={}\nrad={rad}\nstlpec={stlpec}\nv_rade={V_RADE}\nviditelnych={VIDITELNYCH}\n",
                    self.rady.join(",")
                );
            }
            Obr::Kniznica { zalozka, nahodny, zona, poloziek } => {
                let z = match zona.0 {
                    'h' => format!("hlavicka:{}", zona.1),
                    _ => format!("mriezka:{}", zona.1),
                };
                let panel = match self.panel {
                    None => "-".into(),
                    Some((r, None)) => format!("nahodne:{r}:8"),
                    Some((_, Some(i))) => format!("moznosti_nahodne:Zaner:{i}:{ZANROV}"),
                };
                t += &format!(
                    "obrazovka={}\nzalozka={zalozka}\nzona={z}\npoloziek={poloziek}\nstlpcov={STLPCOV}\nradov={RADOV}\n\
                     klavesnica=0\npanel={panel}\n",
                    if *nahodny { "nahodny" } else { "kniznica" }
                );
            }
            Obr::Tematicky(_) => {
                t += "obrazovka=kniznica\nzalozka=Filmy\nzona=hlavicka:0\npoloziek=30\nstlpcov=7\n"
            }
        }
        t
    }

    fn navrhy(&mut self, out: &mut Vec<String>) {
        self.server.zoznam += 1;
        self.server.plagat += 6;
        self.obr = Obr::Kniznica { zalozka: "Filmy", nahodny: true, zona: ('h', 1), poloziek: 6 };
        out.push("S3: náhodný výber – z 40 titulov".into());
    }

    fn zavri_s3(&mut self, out: &mut Vec<String>) {
        if self.s3 {
            self.s3 = false;
            self.menu = None;
            self.detail = None;
            self.panel = None;
            out.push("TV S3: zatvorené".into());
        }
    }

    fn klaves_menu(&mut self, k: Kluc, out: &mut Vec<String>, pohyb: &mut bool) {
        let i = self.menu.unwrap_or(0);
        match k {
            Kluc::Dole | Kluc::Hore => {
                let n = if k == Kluc::Dole { (i + 1).min(MENU.len() - 1) } else { i.saturating_sub(1) };
                self.menu = Some(n);
                *pohyb = true;
            }
            Kluc::Vpravo => {
                self.menu = None;
                if let Obr::Kniznica { zona, poloziek, .. } = &mut self.obr
                    && *poloziek > 0
                {
                    *zona = ('m', 0);
                }
            }
            Kluc::Ok => match MENU[i] {
                "Hladat" => {
                    self.aktivna = i;
                    self.menu = None;
                    self.obr =
                        Obr::Kniznica { zalozka: "Hladat", nahodny: false, zona: ('h', 0), poloziek: 0 };
                    out.push("S3: panel – Hladat".into());
                }
                "NahodnyVyber" => self.navrhy(out),
                "FiltreNahodneho" if matches!(self.obr, Obr::Kniznica { nahodny: true, .. }) => {
                    self.menu = None;
                    self.panel = Some((0, None));
                }
                m @ ("Nastavenia" | "Odhlasit" | "prepinac") => self.nebezpecne.push(m.into()),
                _ => self.menu = None,
            },
            _ => {}
        }
    }

    fn nahlad(&mut self, i: usize, out: &mut Vec<String>) {
        let m = MENU[i];
        if !(S_NAHLADOM.contains(&m) || m.starts_with("Tematicky")) {
            return;
        }
        out.push(format!("S3: náhľad menu – {}", m.split(':').next().unwrap_or(m)));
        self.aktivna = i;
        match m {
            "Filmy" | "Serialy" => {
                self.obr = Obr::Kniznica {
                    zalozka: if m == "Filmy" { "Filmy" } else { "Serialy" },
                    nahodny: false,
                    zona: ('h', 0),
                    poloziek: 60,
                };
                self.server.zoznam += 1;
                self.server.plagat += 14;
            }
            "NahodnyVyber" => {
                self.obr = Obr::Kniznica { zalozka: "Filmy", nahodny: true, zona: ('h', 1), poloziek: 6 };
                self.server.zoznam += 1;
            }
            t if t.starts_with("Tematicky") => {
                self.obr = Obr::Tematicky(i);
                self.otvorene_tematicke.push(MENU[i]);
                self.server.ine += 1;
                self.server.plagat += 14;
            }
            _ => self.obr = Obr::Domov { rad: 0, stlpec: 0 },
        }
    }

    fn klaves_panela(&mut self, k: Kluc, out: &mut Vec<String>) {
        let Some((r, o)) = self.panel else { return };
        match (o, k) {
            (None, Kluc::Dole) => self.panel = Some(((r + 1).min(7), None)),
            (None, Kluc::Hore) => self.panel = Some((r.saturating_sub(1), None)),
            (None, Kluc::Ok) if r == 7 => {
                self.panel = None;
                self.navrhy(out);
            }
            (None, Kluc::Ok) => {
                self.server.ine += 1; // žánre
                self.panel = Some((r, Some(self.zaner.first().copied().unwrap_or(0))));
            }
            (None, Kluc::Spat | Kluc::Vlavo) => self.panel = None,
            (Some(i), Kluc::Dole) => self.panel = Some((r, Some((i + 1).min(ZANROV - 1)))),
            (Some(i), Kluc::Hore) => self.panel = Some((r, Some(i.saturating_sub(1)))),
            (Some(0), Kluc::Ok) => self.zaner.clear(),
            (Some(i), Kluc::Ok) => {
                if let Some(p) = self.zaner.iter().position(|z| *z == i) {
                    self.zaner.remove(p);
                } else {
                    self.zaner.push(i);
                }
            }
            (Some(_), Kluc::Spat | Kluc::Vlavo) => self.panel = Some((r, None)),
            _ => {}
        }
    }

    fn klaves_obsahu(&mut self, k: Kluc, out: &mut Vec<String>) {
        let aktivna = self.aktivna;
        let detail_ide = self.detail_ide;
        let mut otvor_detail = false;
        let mut menu = false;
        match &mut self.obr {
            Obr::Domov { rad, stlpec } => match k {
                Kluc::Vlavo if *stlpec == 0 => menu = true,
                Kluc::Vlavo => *stlpec -= 1,
                Kluc::Vpravo => {
                    *stlpec = (*stlpec + 1).min(V_RADE - 1);
                    if *stlpec >= VIDITELNYCH {
                        self.server.plagat += 1;
                    }
                }
                Kluc::Dole => *rad = (*rad + 1).min(self.rady.len() - 1),
                Kluc::Hore => *rad = rad.saturating_sub(1),
                Kluc::Ok => otvor_detail = true,
                _ => {}
            },
            Obr::Kniznica { zona, poloziek, .. } => match (zona.0, k) {
                ('h', Kluc::Dole) if *poloziek > 0 => *zona = ('m', 0),
                ('h', Kluc::Vlavo) if zona.1 == 0 => menu = true,
                ('h', Kluc::Vlavo) => zona.1 -= 1,
                ('m', Kluc::Dole) => {
                    zona.1 = (zona.1 + STLPCOV).min(*poloziek - 1);
                    self.server.plagat += 7;
                }
                ('m', Kluc::Hore) if zona.1 < STLPCOV => *zona = ('h', 0),
                ('m', Kluc::Hore) => zona.1 -= STLPCOV,
                ('m', Kluc::Vpravo) => zona.1 = (zona.1 + 1).min(*poloziek - 1),
                ('m', Kluc::Vlavo) if zona.1 % STLPCOV == 0 => menu = true,
                ('m', Kluc::Vlavo) => zona.1 -= 1,
                ('m', Kluc::Ok) => otvor_detail = true,
                ('m', Kluc::Spat) => *zona = ('h', 0),
                _ => {}
            },
            Obr::Tematicky(_) => match k {
                Kluc::Vlavo => menu = true,
                _ => {
                    self.obr =
                        Obr::Kniznica { zalozka: "Filmy", nahodny: false, zona: ('m', 0), poloziek: 30 };
                    if k == Kluc::Ok {
                        otvor_detail = true;
                    }
                }
            },
        }
        if menu {
            self.menu = Some(aktivna);
        }
        if otvor_detail {
            self.ok_na_kartu += 1;
            if detail_ide {
                self.detail = Some(self.obr.clone());
                self.server.detail += 1;
                self.server.plagat += 1;
                out.push("S3: detail z pamäte (vek 5 s) · 3 ms".into());
            }
        }
    }

    /// Dávka klávesov robota (jeden krok KLÍČA) → riadky Domova.
    fn klavesy(&mut self, kl: &[Kluc], teraz: u64) -> Vec<String> {
        let mut out = Vec::new();
        let mut pohyb_menu = false;
        let mut cislice = false;
        for &k in kl {
            // KLÍČ: napájanie, prebudenie, ponuka vypnutia
            match k {
                Kluc::Prebud => {
                    self.pohotovost = false;
                    continue;
                }
                Kluc::Napajanie => {
                    self.zavri_s3(&mut out);
                    self.ponuka = Some(0);
                    continue;
                }
                _ if self.pohotovost => continue,
                _ => {}
            }
            if let Some(v) = self.ponuka {
                match k {
                    Kluc::Dole => self.ponuka = Some((v + 1).min(3)),
                    Kluc::Hore => self.ponuka = Some(v.saturating_sub(1)),
                    Kluc::Ok => {
                        self.ponuka = None;
                        match v {
                            0 => self.pohotovost = true,
                            1 => self.restartov += 1,
                            _ => {}
                        }
                    }
                    _ => self.ponuka = None,
                }
                continue;
            }
            if self.film.is_some() {
                match k {
                    Kluc::Stop => {
                        self.film = None;
                        out.push("PREHRAVANIE 0".into());
                    }
                    Kluc::Domov => {
                        self.film = None;
                        out.push("PREHRAVANIE 0".into());
                        self.zavri_s3(&mut out);
                    }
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
                        self.obr = Obr::Domov { rad: 0, stlpec: 0 };
                        self.aktivna = 0;
                        self.server.ine += 1;
                        self.server.plagat += 14;
                        out.push("TV S3: otvorenie z pamäte 12 ms".into());
                    }
                    _ => {}
                }
                continue;
            }
            match k {
                Kluc::Domov => self.zavri_s3(&mut out),
                Kluc::Cislica(_) => cislice = true,
                _ if self.detail.is_some() => match k {
                    Kluc::Spat => self.obr = self.detail.take().unwrap_or(Obr::Domov { rad: 0, stlpec: 0 }),
                    Kluc::Ok => {
                        self.server.prehravanie += 1;
                        out.push("TV S3: prehrať – žiadam plán".into());
                        out.push("PREHRAVANIE 1".into());
                        let epizoda = MENU[self.aktivna] == "Serialy";
                        let dlzka = if epizoda { 45 } else { DLZKA_FILMU };
                        self.film = Some((teraz + dlzka * 60_000, epizoda));
                    }
                    _ => {}
                },
                _ if self.panel.is_some() => self.klaves_panela(k, &mut out),
                _ if self.menu.is_some() => self.klaves_menu(k, &mut out, &mut pohyb_menu),
                _ => self.klaves_obsahu(k, &mut out),
            }
        }
        if cislice && let Obr::Kniznica { zalozka: "Hladat", poloziek, .. } = &mut self.obr {
            self.server.hladanie += 1;
            self.server.plagat += 6;
            *poloziek = 20;
        }
        if pohyb_menu && let Some(i) = self.menu {
            self.nahlad(i, &mut out);
        }
        out
    }

    /// Čas: film dobehol (epizóda → ďalší diel o 5 s).
    fn tik(&mut self, teraz: u64) -> Vec<String> {
        let mut out = Vec::new();
        if let Some((koniec, epizoda)) = self.film
            && teraz >= koniec
        {
            self.film = None;
            out.push("PREHRAVANIE 0".into());
            if epizoda {
                self.server.detail += 1;
                self.server.prehravanie += 1;
                out.push("PREHRAVANIE 1".into());
                self.film = Some((teraz + 45 * 60_000, true));
            }
        }
        out
    }
}

/// Celý deň od polnoci: robot + model; reštart krabičky (OK na Reštartovať) = nový proces robota, beh od nuly.
fn den(
    rozvrh_text: &str,
    zasah: impl Fn(u64) -> Option<(&'static str, bool)>,
    mut m: Model,
    beh_od_s: u64,
) -> (Vec<String>, Model, Vec<Kluc>) {
    const DEN: i64 = 20_448;
    let mut s = Stroj::novy(rozvrh(rozvrh_text));
    let mut riadky = Vec::new();
    let mut klavesy = Vec::new();
    let mut teraz: u64 = 0;
    let mut dalsi_stav = 0;
    let mut start_behu: i64 = -(beh_od_s as i64) * 1000;
    let mut restartov = 0;
    while teraz < 24 * 3_600_000 {
        if m.restartov > restartov {
            restartov = m.restartov;
            s = Stroj::novy(rozvrh(rozvrh_text));
            m.s3 = false;
            m.pohotovost = false;
            start_behu = teraz as i64;
        }
        s.nastav_beh_s(Some(((teraz as i64 - start_behu) / 1000) as u64));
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
                film: m.film.is_some(),
                obraz: !m.pohotovost,
                minuta_dna: Some((teraz / 60_000) as u32 % 1440),
                okno: None,
                okno_druh: "domacnosti".into(),
            };
            s.vstup(&st.riadok(), teraz);
        }
        for r in m.tik(teraz) {
            s.vstup(&format!("DOMOV {r}"), teraz);
        }
        s.tik(teraz, Some(DEN));
        let mut davka = Vec::new();
        for v in s.vezmi() {
            match v {
                Vystup::Kluc(kl) => {
                    let smie_stop = zasah(teraz).is_none_or(|(_, stop)| stop);
                    let klicovy = matches!(kl, Kluc::Prebud);
                    if klicovy || zasah(teraz).is_none() || (smie_stop && kl.zastavuje()) {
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
            let (pred, v_pohotovosti) = (m.server.spolu(), m.pohotovost);
            for r in m.klavesy(&davka, teraz) {
                s.vstup(&format!("DOMOV {r}"), teraz + 50);
            }
            if v_pohotovosti && m.pohotovost {
                m.v_pohotovosti.zoznam += m.server.spolu() - pred;
            }
            s.obrazovka(&m.stav_obrazovky(), teraz + 100);
        }
        teraz = s.termin(teraz).min(dalsi_stav).max(teraz + 50);
    }
    (riadky, m, klavesy)
}

fn pocet(riadky: &[String], co: &str) -> usize {
    riadky.iter().filter(|r| r.contains(co)).count()
}

#[test]
fn rozvrh_zo_suboru() {
    assert_eq!(rozvrh(""), PREDVOLENY_ROZVRH);
    assert_eq!(rozvrh("7:30,10:00,15:00,18:30"), PREDVOLENY_ROZVRH);
    assert_eq!(
        rozvrh("7:30,10:00,15:00,18:30,3:30"),
        [Some(450), Some(600), Some(900), Some(1110), Some(210), Some(220)]
    );
    assert_eq!(rozvrh("8:00,-,16:15,25:00,-"), [Some(480), None, Some(975), None, None, None]);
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

/// Celý typický deň: reštart o 4:00, nočná pohotovosť, štyri bloky s prebudením a pohotovosťou; všetky úkony
/// prejdú, tematické zoznamy menom, štvrtina z dĺžky detailu, nič nebezpečné, v pohotovosti nič na server.
#[test]
fn cely_typicky_den_proti_simulovanemu_serveru() {
    let (r, m, klavesy) = den("", |_| None, Model::novy(), 10_000);
    for b in ["restart", "noc", "rano", "dopoludnie", "popoludnie", "vecer"] {
        assert_eq!(pocet(&r, &format!("ROBOT_MERANIE blok={b} zaciatok")), 1, "{b}: {r:#?}");
    }
    for b in ["noc", "rano", "dopoludnie", "popoludnie", "vecer"] {
        assert_eq!(pocet(&r, &format!("blok={b} uspesnych=")), 1, "{b}: {r:#?}");
    }
    assert_eq!(m.restartov, 1, "reštart o 4:00");
    assert_eq!(pocet(&r, "vysledok=vynechane"), 0, "{r:#?}");
    assert!(pocet(&r, "vynechanych=0 filmov=") >= 5 && pocet(&r, "dovody=-") >= 5, "{r:#?}");
    // deň: prebudenie 4×, 10 úkonov, pohotovosť 4×
    assert_eq!(pocet(&r, "ROBOT_MERANIE den=2025-12-26 blok=den uspesnych=18 vynechanych=0"), 1, "{r:#?}");
    assert_eq!(pocet(&r, "ukon=pohotovost krok=7 vysledok=ok"), 5, "{r:#?}");
    assert!(m.pohotovost, "noc v pohotovosti");
    assert_eq!(m.otvorene_tematicke, vec![MENU[9], MENU[10]], "ZLATÝ FOND a ROZPRÁVKY menom");
    assert!(r.iter().any(|x| x.contains("film zaciatok volba=hladanie plan_min=25")), "štvrtina zo 100 min");
    assert!(m.nebezpecne.is_empty(), "{:?}", m.nebezpecne);
    assert!(m.zaner.is_empty(), "žáner späť na Všetky: {:?}", m.zaner);
    assert_eq!(m.v_pohotovosti.items(), 0);
    assert!(klavesy.len() < 900, "{}", klavesy.len());
    let s = m.server;
    eprintln!("[H] simulovaný typický deň: {s:?}, /items spolu {}", s.items());
    assert!((10..=80).contains(&s.items()), "{s:?}");
}

/// Prázdny rad Pokračovať (prvý deň) – úkon sa vynechá s dôvodom, ostatné idú.
#[test]
fn rad_nenajdeny_vynecha_a_zapise() {
    let mut m = Model::novy();
    m.rady = vec!["x.sezonne", "core.latest_movies"];
    let (r, _, _) = den("7:30,-,-,-,-", |_| None, m, 10_000);
    assert_eq!(pocet(&r, "ukon=pokracovat krok=10 vysledok=vynechane dovod=rad_nenajdeny"), 1, "{r:#?}");
    assert!(pocet(&r, "blok=rano uspesnych=2 vynechanych=1 filmov=0 min=") == 1, "{r:#?}");
    assert!(pocet(&r, "dovody=pokracovat_rad_nenajdeny:1") == 1, "{r:#?}");
}

/// Teplo: núdza uprostred filmu – robot film zastaví (Stop, Domov) a úkon vynechá; ďalší úkon po chladnutí.
#[test]
fn nudza_zastavi_film_a_ukon_vynecha() {
    let nudza = |t: u64| (70_200_000..71_400_000).contains(&t).then_some(("nudza", true));
    let (r, m, _) = den("-,-,-,18:30,-", nudza, Model::novy(), 10_000);
    assert_eq!(pocet(&r, "vysledok=prerusene dovod=nudza"), 1, "{r:#?}");
    assert_eq!(pocet(&r, "film vysledok=prerusene_nudza"), 1, "{r:#?}");
    assert_eq!(pocet(&r, "ukon=hladanie krok=0 vysledok=zaciatok"), 1, "{r:#?}");
    assert!(pocet(&r, "dovody=prerusene_nudza:1") >= 1, "{r:#?}");
    assert!(m.nebezpecne.is_empty());
}

/// Človek: brána zatvorená – robot nič nestlačí, úkon vynechá, potom pokračuje.
#[test]
fn clovek_ma_prednost() {
    let clovek = |t: u64| (36_600_000..38_000_000).contains(&t).then_some(("clovek", false));
    let (r, _, _) = den("-,10:00,-,-,-", clovek, Model::novy(), 10_000);
    assert_eq!(pocet(&r, "vysledok=prerusene dovod=clovek"), 1, "{r:#?}");
    assert_eq!(pocet(&r, "blok=dopoludnie uspesnych="), 1, "{r:#?}");
}

/// Detail sa neotvorí – úkon sa vynechá bez opakovania (každý najviac jedno OK na kartu), deň ide ďalej.
#[test]
fn chyba_bez_opakovania() {
    let mut m = Model::novy();
    m.detail_ide = false;
    let (r, m, _) = den("", |_| None, m, 10_000);
    assert!(pocet(&r, "dovod=stav_Obrazovka_detail") >= 6, "{r:#?}");
    assert!(m.ok_na_kartu <= 8, "bez opakovania: {}", m.ok_na_kartu);
    assert_eq!(m.server.detail, 0);
    assert!(m.zaner.is_empty(), "filtre späť aj po chybe");
}

/// Reštart len po hodine behu (po reštarte sa nezopakuje); nočná pohotovosť len krátko po štarte krabičky.
#[test]
fn restart_len_po_hodine_behu() {
    let (r, m, _) = den("-,-,-,-,0:05", |_| None, Model::novy(), 600);
    assert_eq!(m.restartov, 0);
    assert_eq!(pocet(&r, "blok=restart vynechany beh_s="), 1, "{r:#?}");
    // krabička beží krátko (ako po reštarte) – na noc pohotovosť
    assert_eq!(pocet(&r, "blok=noc zaciatok"), 1, "{r:#?}");
    assert!(m.pohotovost);
}

/// Reštart procesu: hotové bloky z `/run` – blok sa v ten deň nezopakuje.
#[test]
fn restart_procesu_nezopakuje_blok() {
    let mut s = Stroj::novy(PREDVOLENY_ROZVRH);
    s.nacitaj_hotove("20448 0\n20448 3\n");
    assert_eq!(s.hotove_text(), "20448 0\n20448 3\n");
    let st = crate::hyfa::Stav { smie: true, minuta_dna: Some(1115), ..Default::default() };
    s.vstup(&st.riadok(), 1);
    s.tik(2, Some(20_448));
    assert!(!s.vezmi().iter().any(|v| matches!(v, Vystup::Riadok(r) if r.contains("zaciatok"))));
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

/// Režim, napájanie, prebudenie a CEC: robot na meranie – plná Hýfa aj bez obrazu; napájanie len pri otvorenej
/// bráne, prebudenie vždy; kým riadi robot, žiadne CEC televízoru; človek to vráti. Pri obraze u používateľa nikdy.
#[test]
fn rezim_napajanie_prebudenie_a_cec() {
    use sklenik_korene::hyfa::RezimHyfy as R;
    let mut n = sklenik_karta::NastavenieZariadenia { robot_meranie: Some(true), ..Default::default() };
    assert_eq!(rezim(Some(&n), None, true, false), (R::Plna, "robot_meranie"));
    assert!(argument().is_some_and(|a| a == "--meranie=predvolene"));
    assert!(
        kluc_klica(Kluc::Napajanie, true, false) && !vezmi_napajanie(),
        "napájanie len pri otvorenej bráne"
    );
    assert!(kluc_klica(Kluc::Napajanie, true, true) && vezmi_napajanie() && !vezmi_napajanie());
    assert!(kluc_klica(Kluc::Prebud, true, false) && vezmi_prebudenie());
    assert!(!kluc_klica(Kluc::Ok, true, true));
    assert!(bez_cec_tv() && robot_vypina(), "riadi robot");
    clovek();
    assert!(!bez_cec_tv() && !robot_vypina(), "človek vráti CEC aj ponuku");
    n.robot_rozvrh = Some("8:00".into());
    rezim(Some(&n), None, true, false);
    assert_eq!(argument().as_deref(), Some("--meranie=8:00"));
    n.pouzivatel = true;
    n.uplatni_rezim_pouzivatela();
    assert_ne!(rezim(Some(&n), None, true, true).1, "robot_meranie");
    assert!(argument().is_none() && !bez_cec_tv());
    // H474: kľúč vlastníka na skúšobnom kanáli robota smie, kľúč kamaráta (stabilný kanál) nie
    n.kanal_pouzivatel_skuska = Some(true);
    n.robot_meranie = Some(true);
    n.uplatni_rezim_pouzivatela();
    assert_eq!(rezim(Some(&n), None, true, true).1, "robot_meranie");
    n.kanal_pouzivatel_skuska = Some(false);
    n.uplatni_rezim_pouzivatela();
    assert_ne!(rezim(Some(&n), None, true, true).1, "robot_meranie");
}

/// H488: robot na diaľku (HYFA.TXT) bez zmeny karty; veto na karte platí, u používateľa nikdy.
#[test]
fn robot_na_dialku_bez_zmeny_karty() {
    use sklenik_korene::hyfa::RezimHyfy as R;
    let mut n = sklenik_karta::NastavenieZariadenia::default();
    assert_eq!(rezim(Some(&n), Some(R::Robot), true, false), (R::Plna, "robot_meranie"));
    assert_eq!(argument().as_deref(), Some("--meranie=predvolene"));
    assert_eq!(rezim(Some(&n), Some(R::RobotSkuska), true, false).1, "robot_meranie");
    assert_eq!(argument().as_deref(), Some("--meranie=skuska"));
    // koniec skúšky v HYFA.TXT = bežná Hýfa
    assert_eq!(rezim(Some(&n), Some(R::Plna), true, true), (R::Plna, "dialka_hyfa_krabicky"));
    assert!(argument().is_none());
    n.robot_meranie = Some(false);
    assert_eq!(rezim(Some(&n), Some(R::Robot), true, true).0, R::Sledovanie);
    n.robot_meranie = None;
    n.robot = Some(false);
    assert_eq!(rezim(Some(&n), Some(R::Robot), true, true).0, R::Vypnuta);
    n.robot = None;
    n.pouzivatel = true;
    n.uplatni_rezim_pouzivatela();
    assert_eq!(rezim(Some(&n), Some(R::Robot), true, true).0, R::Sledovanie);
    n.kanal_pouzivatel_skuska = Some(true);
    assert_eq!(rezim(Some(&n), Some(R::RobotSkuska), true, true).0, R::Sledovanie);
    assert!(argument().is_none());
}

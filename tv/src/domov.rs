//! Domovská obrazovka TV (Domov): rozloženie prvkov, zameranie a odozva na udalosti.
//!
//! Dve usporiadania podľa stupnice TV: **mozaika dlaždíc (Mozaika)** pri menšom a bežnom písme (mierka do 1,2;
//! rozloženie ako v návrhu `varianty/domov_2.png`) a **po radoch** pri väčšom a najväčšom písme – hlavička (hodiny,
//! dátum, meniny, počasie) a skupiny Aplikácie, Pokračovať, Zdroje, Systém v mriežke so zalomením; obrazovka sa
//! posunie nadol, keď zameraný rad nie je celý v bezpečnej ploche.

use crate::navigacia::{self, Obdlznik, Smer};
use crate::udalosti::{Akcia, DruhZdroja, Kluc, UdajeDomova, Udalost};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{self, StupnicaTv};
use orchidea_vzhlad::prvky_tv::rez_hodin;
use std::sync::atomic::{AtomicU64, Ordering};

/// H36: počítadlo verzií obsahu Domova (údaje, stupnica) – kreslenie podľa nej vie, kedy uložené kusy obrazu neplatia.
static VERZIE: AtomicU64 = AtomicU64::new(1);

pub(crate) fn nova_verzia() -> u64 {
    VERZIE.fetch_add(1, Ordering::Relaxed)
}

/// Prvok Domova, na ktorý sa dá zamerať.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrvokDomova {
    Aplikacia(Aplikacia),
    PridatModul,
    Pocasie,
    Pokracovat(usize),
    Zdroj(DruhZdroja),
    /// Nastavenia, Stav krabičky, Aktualizácie, Vypnúť
    System(Aplikacia),
}

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Panely Mozaiky: Aplikácie, Dnes, Počasie, Pokračovať, Zdroje, Systém (`vzhlad::miery::panely_mozaiky`) –
/// H208: na hranici plochy akcie stupnice `st` (orezanie televízora).
pub fn panely(st: &StupnicaTv) -> [Obdlznik; 6] {
    miery::panely_mozaiky(st).map(|(x, y, w, h)| Obdlznik::novy(x, y, w, h))
}

/// **H208:** roh ozdoby Domova (výzdoba témy – `vzhlad::ozdoby::ozdoba_domova`): pravý horný roh panela
/// Aplikácie; ozdoby siahajú najviac 20 bodov nad roh (rozsah kreslenia 40) – pri malom okraji (televízor bez
/// orezania) je roh o 4 body nižšie, aby bola ozdoba celá v obraze s odstupom 8 bodov od okraja viditeľného obrazu
/// (nižšie nie – zasiahla by do ikony Živej TV pod ňou).
pub fn roh_ozdoby(st: &StupnicaTv) -> (f32, f32) {
    let ap = panely(st)[0];
    (ap.x + ap.w, ap.y.max(st.okraje.y as f32 + 28.0))
}

/// Veľkosť ikony aplikácie na Domove (body).
pub const IKONA_APLIKACIE: f32 = 128.0;

/// Ikona aplikácie č. `i` (0–7, dva rady po štyroch) v paneli Aplikácie a šírka jej bunky (pre popis). Rozostup
/// radov 100 bodov (pôvodne 88): pod menom sa zmestí podnázov „IPTV“ Živej TV aj na TV 43″ pri bežnom písme
/// (vlastník 9. 12., H161) bez dotyku rámika zameranej dlaždice pod ňou.
pub fn bunka_aplikacie(st: &StupnicaTv, i: usize) -> (Obdlznik, f32) {
    let ap = panely(st)[0];
    let bunka = (ap.w - 64.0) / 4.0;
    let (r, c) = (i / 4, i % 4);
    let x = ap.x + 32.0 + c as f32 * bunka + (bunka - IKONA_APLIKACIE) / 2.0;
    let y = ap.y + 92.0 + r as f32 * (IKONA_APLIKACIE + 100.0);
    (Obdlznik::novy(x, y, IKONA_APLIKACIE, IKONA_APLIKACIE), bunka)
}

/// Karty Pokračovať: veľká a dve menšie.
pub fn karty_pokracovania(st: &StupnicaTv) -> [Obdlznik; 3] {
    let pk = panely(st)[3];
    let (vw, vh) = (532.0, 300.0);
    let vy = pk.y + 92.0;
    let (mw, mh) = (pk.w - 64.0 - vw - 32.0, (vh - 24.0) / 2.0);
    [
        Obdlznik::novy(pk.x + 32.0, vy, vw, vh),
        Obdlznik::novy(pk.x + 32.0 + vw + 32.0, vy, mw, mh),
        Obdlznik::novy(pk.x + 32.0 + vw + 32.0, vy + mh + 24.0, mw, mh),
    ]
}

/// Položka č. `i` (mriežka 2 × 2, ikona 44 bodov s popisom vpravo) v paneli `panel` (Zdroje, Systém).
/// Položka `i` v paneli (dva stĺpce, druhý `stlpec` bodov od prvého). Rozostup radov 60 bodov: rámik zameranej
/// položky (odstup a hrúbka) sa nedotkne položky pod ňou (vlastník 6. 12. na 02).
fn polozka_v_paneli(panel: Obdlznik, i: usize, stlpec: f32) -> Obdlznik {
    let (r, c) = (i / 2, i % 2);
    Obdlznik::novy(panel.x + 32.0 + c as f32 * stlpec, panel.y + 76.0 + r as f32 * 60.0, 260.0, 44.0)
}

/// Šírka rozsahu položky s popisom vpravo (Zdroje, Systém): ikona, popis a rámik pri zameraní – po susednú bunku.
pub const SIRKA_POLOZKY_VEDLA: f32 = 340.0;

/// Zdroj č. `i` z `DruhZdroja::VSETKY` v paneli Zdroje (USB zariadenie, Karta / Stiahnuté). Druhý stĺpec je ďalej
/// vpravo, aby sa rámik zameranej položky nedotkol susednej ikony (vlastník 6. 12. na 02).
pub fn polozka_zdroja(st: &StupnicaTv, i: usize) -> Obdlznik {
    polozka_v_paneli(panely(st)[4], i, 340.0)
}

/// Položky Systému: Nastavenia, Stav krabičky, Aktualizácie.
pub const POLOZKY_SYSTEMU: [Aplikacia; 3] =
    [Aplikacia::Nastavenia, Aplikacia::StavKrabicky, Aplikacia::Aktualizacie];

/// Položka Systému č. `i`.
pub fn polozka_systemu(st: &StupnicaTv, i: usize) -> Obdlznik {
    polozka_v_paneli(panely(st)[5], i, 292.0)
}

/// Vypnúť – samostatne vpravo hore v paneli Systém (ďaleko od Aktualizácií); obsah sa zarovná vpravo.
pub fn tlacidlo_vypnut(st: &StupnicaTv) -> Obdlznik {
    let sy = panely(st)[5];
    Obdlznik::novy(sy.x + sy.w - 32.0 - 200.0, sy.y + 26.0, 200.0, 40.0)
}

/// Prvky Domova a ich polohy pre údaje `u` (bežná veľkosť písma) a stupnicu `st` (H208: orezanie televízora).
pub fn rozlozenie(u: &UdajeDomova, st: &StupnicaTv) -> Vec<(PrvokDomova, Obdlznik)> {
    let mut v = Vec::new();
    // Aplikácie: 2 rady po 4 bunkách – najviac 6 aplikácií, potom „Všetky“ a „Pridať modul“
    let mut bunky: Vec<PrvokDomova> =
        u.aplikacie.iter().take(6).map(|a| PrvokDomova::Aplikacia(*a)).collect();
    bunky.push(PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie));
    bunky.push(PrvokDomova::PridatModul);
    for (i, p) in bunky.into_iter().enumerate() {
        v.push((p, bunka_aplikacie(st, i).0));
    }
    v.push((PrvokDomova::Pocasie, panely(st)[2]));
    for (i, k) in karty_pokracovania(st).iter().enumerate().take(u.pokracovanie.len()) {
        v.push((PrvokDomova::Pokracovat(i), *k));
    }
    // Zdroje 2 + 1 (len pripojené sa dajú otvoriť – nepripojené sú tlmené a preskočia sa)
    for (i, d) in DruhZdroja::VSETKY.iter().enumerate() {
        if u.zdroje.iter().any(|(z, pripojeny)| z == d && *pripojeny) {
            v.push((PrvokDomova::Zdroj(*d), polozka_zdroja(st, i)));
        }
    }
    for (i, a) in POLOZKY_SYSTEMU.iter().enumerate() {
        v.push((PrvokDomova::System(*a), polozka_systemu(st, i)));
    }
    v.push((PrvokDomova::System(Aplikacia::Vypnut), tlacidlo_vypnut(st)));
    v
}

/// Usporiadanie Domova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usporiadanie {
    /// mozaika dlaždíc (menšie a bežné písmo)
    Mozaika,
    /// po radoch (väčšie a najväčšie písmo)
    Riadky,
}

/// Nad touto mierkou stupnice sa Domov usporiada po radoch.
pub const MIERKA_RIADKOV: f32 = 1.2;

/// **H208 (D1 kontroly H211):** najväčšie zvislé orezanie televízora (body), pri ktorom sa Mozaika ešte zmestí –
/// panely majú pevné výšky (Aplikácie 528, Dnes ~124 – H238, do H238 248 –, karty Pokračovať 300); pri väčšom (od 48 bodov) by karty
/// a položky vypadli z panelov, preto sa Domov usporiada po radoch (posúvajú sa – zmestia sa vždy). 32 bodov je
/// rovnaká rezerva ako do H208 (panely na 56 bodoch).
pub const OREZANIE_MOZAIKY: u16 = 32;

impl Usporiadanie {
    pub fn pre(st: &StupnicaTv) -> Usporiadanie {
        if st.mierka > MIERKA_RIADKOV || st.okraje.y > OREZANIE_MOZAIKY {
            Usporiadanie::Riadky
        } else {
            Usporiadanie::Mozaika
        }
    }
}

/// Rozloženie po radoch – polohy na celej „stránke“ (pred posunom obrazovky nadol), body 1920 × 1080.
#[derive(Debug, Clone, PartialEq)]
pub struct RozlozenieRiadkov {
    /// základné čiary hodín, dátumu, menín a riadku s obcou a zdrojom počasia
    pub zaklad_hodin: f32,
    pub zaklad_datumu: f32,
    pub zaklad_menin: f32,
    pub zaklad_zdroja: f32,
    /// blok počasia v hlavičke (prvok Počasie)
    pub pocasie: Obdlznik,
    /// nadpisy skupín: kľúč textu (R9), základná čiara, rad
    pub nadpisy: Vec<(&'static str, f32, usize)>,
    /// šírka bunky ikony (popis pod ikonou)
    pub bunka: f32,
    /// rady: horný a dolný okraj (s nadpisom a popismi; rad 0 = hlavička)
    pub riadky: Vec<(f32, f32)>,
    /// prvky na zameranie: prvok, poloha, rad
    pub prvky: Vec<(PrvokDomova, Obdlznik, usize)>,
    /// všetky zdroje vrátane nepripojených (kreslia sa tlmene): druh, poloha, rad
    pub zdroje: Vec<(DruhZdroja, Obdlznik, usize)>,
}

/// Stavba rozloženia po radoch – skupina s nadpisom a radmi prvkov pod sebou.
struct Stavba {
    st: StupnicaTv,
    nadpisy: Vec<(&'static str, f32, usize)>,
    riadky: Vec<(f32, f32)>,
    prvky: Vec<(PrvokDomova, Obdlznik, usize)>,
    zdroje: Vec<(DruhZdroja, Obdlznik, usize)>,
    y: f32,
}

impl Stavba {
    /// Skupina: nadpis nad prvým radom, rady prvkov (y v obdĺžnikoch sa doplní); `nad` a `pod` – miesto nad prvkom
    /// (zväčšenie pri zameraní) a pod ním (popisy, rámik).
    fn skupina(
        &mut self,
        nadpis: &'static str,
        rady: Vec<Vec<(PrvokDomova, bool, Obdlznik)>>,
        nad: f32,
        pod: f32,
    ) {
        let r = |b: f32| self.st.rozmer(b);
        for (i, rad) in rady.into_iter().enumerate() {
            let cislo = self.riadky.len();
            let horny = self.y;
            if i == 0 {
                self.nadpisy.push((nadpis, self.y + self.st.text.velkost, cislo));
                self.y += self.st.text.velkost + r(28.0);
            }
            let iy = self.y + nad;
            let mut vyska: f32 = 0.0;
            for (p, zameratelny, o) in rad {
                let o = Obdlznik::novy(o.x, iy, o.w, o.h);
                vyska = vyska.max(o.h);
                if let PrvokDomova::Zdroj(d) = p {
                    self.zdroje.push((d, o, cislo));
                }
                if zameratelny {
                    self.prvky.push((p, o, cislo));
                }
            }
            self.y = iy + vyska + pod;
            self.riadky.push((horny, self.y));
            self.y += r(32.0);
        }
        self.y += r(16.0);
    }
}

/// Rozloženie po radoch pre údaje `u` a stupnicu `st`.
pub fn rozlozenie_riadkov(u: &UdajeDomova, st: &StupnicaTv) -> RozlozenieRiadkov {
    let r = |b: f32| st.rozmer(b);
    let (xl, xp, yh) = (st.okraj_x(), W - st.okraj_x(), st.okraj_y());
    let hodiny = rez_hodin(st, 1.5);
    let zaklad_hodin = yh + r(8.0) + hodiny.velkost;
    let sirka_hodin = Kreslic::novy(1.0, 1.0, 1.0, 0).sirka_cisel("00:00", hodiny);
    let px = xl + sirka_hodin + r(48.0);
    let ph = (hodiny.velkost + r(16.0)).max(st.nadpis.velkost + st.popis.velkost + r(40.0));
    let pocasie = Obdlznik::novy(px, yh, xp - px, ph);
    let zaklad_datumu = (yh + ph).max(zaklad_hodin) + r(24.0) + st.text.velkost;
    let zaklad_menin = zaklad_datumu + r(16.0) + st.popis.velkost;
    let zaklad_zdroja = zaklad_menin + r(16.0) + st.popis.velkost;
    let mut z = Stavba {
        st: *st,
        nadpisy: Vec::new(),
        riadky: vec![(yh, zaklad_zdroja + r(12.0))],
        prvky: vec![(PrvokDomova::Pocasie, pocasie, 0)],
        zdroje: Vec::new(),
        y: zaklad_zdroja + r(12.0) + r(40.0),
    };
    let bunka = r(208.0);
    let v_rade = (((xp - xl) / bunka).floor() as usize).max(1);
    // Aplikácie: najviac 6, potom „Všetky“ a „Pridať modul“
    let mut aplikacie: Vec<(PrvokDomova, bool)> =
        u.aplikacie.iter().take(6).map(|a| (PrvokDomova::Aplikacia(*a), true)).collect();
    aplikacie.push((PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie), true));
    aplikacie.push((PrvokDomova::PridatModul, true));
    let ikony = |polozky: &[(PrvokDomova, bool)], s: f32| -> Vec<Vec<(PrvokDomova, bool, Obdlznik)>> {
        polozky
            .chunks(v_rade)
            .map(|rad| {
                rad.iter()
                    .enumerate()
                    .map(|(c, (p, ok))| {
                        (*p, *ok, Obdlznik::novy(xl + c as f32 * bunka + (bunka - s) / 2.0, 0.0, s, s))
                    })
                    .collect()
            })
            .collect()
    };
    // pod ikonou dva riadky popisu (zameraná ikona má popis nižšie – pod rámikom)
    let popisy = 28.0 + 2.0 * st.popis.velkost + 12.0 + 0.4 * st.popis.velkost;
    z.skupina("domov.aplikacie", ikony(&aplikacie, r(144.0)), 8.0, popisy);
    // Pokračovať – karty 16 : 9 (zameraná je o 5 % väčšia a má rámik)
    if !u.pokracovanie.is_empty() {
        let (kw, kh, km) = (r(320.0), r(180.0), r(32.0));
        let v_rade_kariet = ((((xp - xl) + km) / (kw + km)).floor() as usize).max(1);
        let rezerva = kh * (miery::TV_ZAMERANE_ZVACSENIE - 1.0) / 2.0 + 12.0;
        let karty: Vec<Vec<(PrvokDomova, bool, Obdlznik)>> = (0..u.pokracovanie.len())
            .collect::<Vec<_>>()
            .chunks(v_rade_kariet)
            .map(|rad| {
                rad.iter()
                    .enumerate()
                    .map(|(c, i)| {
                        (
                            PrvokDomova::Pokracovat(*i),
                            true,
                            Obdlznik::novy(xl + c as f32 * (kw + km), 0.0, kw, kh),
                        )
                    })
                    .collect()
            })
            .collect();
        z.skupina("domov.pokracovat", karty, rezerva, rezerva);
    }
    let zdroje: Vec<(PrvokDomova, bool)> = DruhZdroja::VSETKY
        .iter()
        .map(|d| (PrvokDomova::Zdroj(*d), u.zdroje.iter().any(|(q, p)| q == d && *p)))
        .collect();
    z.skupina("domov.zdroje", ikony(&zdroje, r(96.0)), 8.0, popisy);
    let mut system: Vec<(PrvokDomova, bool)> =
        POLOZKY_SYSTEMU.iter().map(|a| (PrvokDomova::System(*a), true)).collect();
    system.push((PrvokDomova::System(Aplikacia::Vypnut), true));
    z.skupina("domov.system", ikony(&system, r(96.0)), 8.0, popisy);
    let Stavba { nadpisy, riadky, prvky, zdroje, .. } = z;
    RozlozenieRiadkov {
        zaklad_hodin,
        zaklad_datumu,
        zaklad_menin,
        zaklad_zdroja,
        pocasie,
        nadpisy,
        bunka,
        riadky,
        prvky,
        zdroje,
    }
}

/// Stav Domova: údaje, rozloženie a zameranie.
/// Vlastná dlaždica aplikácie: meno a ikona z karty vlastníka (`nastav_dlazdicu`).
#[derive(Debug, Clone)]
struct VlastnaDlazdica {
    aplikacia: Aplikacia,
    meno: Option<String>,
    ikona: Option<std::sync::Arc<orchidea_formaty::obraz::Obraz>>,
    /// pripravený štvorec (strana v obrazových bodoch, body) pre terajšie rozloženie
    stvorec: Option<(usize, Vec<u32>)>,
}

/// Poradie aplikácií na Domove: **LÝRA → server médií → doplnok vlastníka (S2) → Živá TV → Web** na začiatku,
/// ostatné v poradí od hostiteľa – jediné miesto je `vzhlad::ikony_aplikacii::PORADIE_DOMOVA` (vlastník 12. 12.
/// 11:07, H242 – nahrádza 9. 12. 14:42 H161; skôr LÝRA → server médií → doplnok, 6. 12., A 7455405194).
fn poradie_aplikacii(v: &mut Vec<Aplikacia>) {
    orchidea_vzhlad::ikony_aplikacii::zorad_pre_domov(v);
}

#[derive(Debug, Clone)]
pub struct Domov {
    udaje: UdajeDomova,
    /// vlastné mená a ikony dlaždíc (z karty vlastníka)
    dlazdice: Vec<VlastnaDlazdica>,
    stupnica: StupnicaTv,
    riadky: Option<RozlozenieRiadkov>,
    /// polohy na obrazovke (po posune nadol)
    prvky: Vec<(PrvokDomova, Obdlznik)>,
    /// polohy na stránke a číslo radu (pri Mozaike rad 0)
    strana: Vec<(Obdlznik, usize)>,
    posun: f32,
    zameranie: usize,
    /// otvorené okno „Vypnúť?“; `true` = zameraný Vypnúť (predvolene Zrušiť)
    potvrdenie: Option<bool>,
    /// H36: verzia obsahu – nová pri každej zmene údajov (okrem času, dátumu a počasia) alebo stupnice
    /// ([`Domov::verzia`]); verzia počasia zvlášť ([`Domov::verzia_pocasia`])
    verzia: u64,
    verzia_pocasia: u64,
    /// **H383:** počet dní predpovede v paneli Počasie (Nastavenia → Počasie → Počet dní: 3, 5 alebo 7)
    dni_pocasia: u8,
}

/// **H383:** povolené počty dní predpovede (Nastavenia → Počasie → Počet dní); prvý je predvolený.
pub const DNI_POCASIA: [u8; 3] = [3, 5, 7];

/// **H383:** počet dní z karty či voľby – len 3, 5 alebo 7, inak predvolené 3.
pub fn platne_dni_pocasia(n: u8) -> u8 {
    if DNI_POCASIA.contains(&n) { n } else { DNI_POCASIA[0] }
}

/// Rozsah ikony s popisom pod ňou (bunka `bunka`, rez popisu `popis`): zväčšenie pri zameraní, rámik, tieň zdvihnutej
/// ikony a dva riadky popisu (pod zameranou ikonou nižšie).
fn rozsah_ikony(o: Obdlznik, bunka: f32, popis: f32) -> Obdlznik {
    let x = o.x + o.w / 2.0 - bunka / 2.0 - 4.0;
    let h = 24.0 + o.w + 28.0 + 2.0 * popis + 12.0 + 0.4 * popis + 24.0;
    Obdlznik::novy(x, o.y - 24.0, bunka + 8.0, h)
}

impl Domov {
    /// Domov s údajmi `u` pri bežnom písme (referenčná stupnica); zameranie na prvej karte Pokračovať, inak na
    /// prvej aplikácii.
    pub fn novy(u: UdajeDomova) -> Domov {
        Domov::so_stupnicou(u, StupnicaTv::REFERENCNA)
    }

    /// Domov so stupnicou TV `st` (z EDID a voľby „veľkosť písma“) – nad mierkou 1,2 usporiadanie po radoch.
    pub fn so_stupnicou(mut u: UdajeDomova, st: StupnicaTv) -> Domov {
        poradie_aplikacii(&mut u.aplikacie);
        let mut d = Domov {
            udaje: u,
            dlazdice: Vec::new(),
            stupnica: st,
            riadky: None,
            prvky: Vec::new(),
            strana: Vec::new(),
            posun: 0.0,
            zameranie: 0,
            potvrdenie: None,
            verzia: nova_verzia(),
            verzia_pocasia: nova_verzia(),
            dni_pocasia: DNI_POCASIA[0],
        };
        d.rozloz(None);
        d
    }

    /// Nové rozloženie (údaje, stupnica); zameranie ostane na prvku `predtym`, ak ešte je.
    fn rozloz(&mut self, predtym: Option<PrvokDomova>) {
        let polozky: Vec<(PrvokDomova, Obdlznik, usize)> = match Usporiadanie::pre(&self.stupnica) {
            Usporiadanie::Mozaika => {
                self.riadky = None;
                rozlozenie(&self.udaje, &self.stupnica).into_iter().map(|(p, o)| (p, o, 0)).collect()
            }
            Usporiadanie::Riadky => {
                let r = rozlozenie_riadkov(&self.udaje, &self.stupnica);
                let v = r.prvky.clone();
                self.riadky = Some(r);
                v
            }
        };
        self.strana = polozky.iter().map(|(_, o, r)| (*o, *r)).collect();
        self.prvky = polozky.iter().map(|(p, o, _)| (*p, *o)).collect();
        self.zameranie = predtym
            .and_then(|p| self.prvky.iter().position(|(q, _)| *q == p))
            .unwrap_or_else(|| self.predvolene());
        self.posun = 0.0;
        self.posun = self.posun_pre(self.zameranie);
        self.premietni();
        self.priprav_dlazdice();
    }

    /// Vlastné meno a ikona dlaždice aplikácie `a` z karty vlastníka (KLÍČ ich prečíta; do záznamu nejdú). `meno`
    /// sa očistí od riadiacich znakov a skráti (`dlazdica::NAJDLHSIE_MENO`); `ikona` = bajty PNG alebo JPEG
    /// ľubovoľnej veľkosti – nečitateľná ikona alebo `None` = naša ikona. Obe `None` = späť na naše meno a ikonu.
    pub fn nastav_dlazdicu(&mut self, a: Aplikacia, meno: Option<&str>, ikona: Option<&[u8]>) -> Akcia {
        let meno = meno.and_then(crate::dlazdica::ocisti_meno);
        let ikona = ikona.and_then(crate::dlazdica::nacitaj).map(std::sync::Arc::new);
        self.dlazdice.retain(|d| d.aplikacia != a);
        if meno.is_some() || ikona.is_some() {
            self.dlazdice.push(VlastnaDlazdica { aplikacia: a, meno, ikona, stvorec: None });
        }
        self.priprav_dlazdice();
        // H36: iné meno alebo ikona = nové kusy (uložené kusy so starou dlaždicou neplatia)
        self.verzia = nova_verzia();
        Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
    }

    /// Štvorce vlastných ikon pre rozmer dlaždíc v terajšom rozložení (2 × body, zameraná je o 5 % väčšia).
    fn priprav_dlazdice(&mut self) {
        for d in &mut self.dlazdice {
            let Some(ikona) = &d.ikona else { continue };
            let Some((_, o)) = self.prvky.iter().find(|(p, _)| *p == PrvokDomova::Aplikacia(d.aplikacia))
            else {
                continue;
            };
            let px = (o.w * miery::TV_ZAMERANE_ZVACSENIE * 2.0).ceil() as usize;
            if d.stvorec.as_ref().is_some_and(|(n, _)| *n == px) {
                continue;
            }
            d.stvorec = crate::dlazdica::stvorec(ikona, px).map(|b| (px, b));
        }
    }

    /// Meno dlaždice aplikácie `a` (vlastné z karty, inak z katalógu textov).
    pub fn meno_aplikacie(&self, j: crate::texty::Jazyk, a: Aplikacia) -> &str {
        self.vlastne_meno(a).unwrap_or_else(|| crate::texty::aplikacia(j, a))
    }

    /// Vlastné meno dlaždice `a` z karty vlastníka (kreslí sa v jednom riadku, dlhé sa skráti „…“).
    pub fn vlastne_meno(&self, a: Aplikacia) -> Option<&str> {
        self.dlazdice.iter().find(|d| d.aplikacia == a).and_then(|d| d.meno.as_deref())
    }

    /// Vlastný štvorec ikony dlaždice `a` (pripravený pre terajšie rozloženie).
    pub fn ikona_aplikacie(&self, a: Aplikacia) -> Option<orchidea_vzhlad::prvky_tv::Obrazok<'_>> {
        let d = self.dlazdice.iter().find(|d| d.aplikacia == a)?;
        let (n, body) = d.stvorec.as_ref()?;
        Some(orchidea_vzhlad::prvky_tv::Obrazok { body, w: *n, h: *n })
    }

    /// Posun obrazovky nadol pre zameranie `i`: terajší posun, keď je rad zameraného prvku celý v bezpečnej ploche;
    /// inak **len o toľko, aby bol celý viditeľný** (pri pohybe nadol rad dole, nahor rad hore) a nikdy za koniec
    /// obsahu – rady nad zameraným ostanú na obrazovke. (Skôr sa zameraný rad dával hore a pod ním ostávalo
    /// prázdne pozadie – vlastník 5. 12. na 05 pri písme Väčšie: „obrazovky bez grafiky, len modré pozadie“.)
    fn posun_pre(&self, i: usize) -> f32 {
        let Some(r) = &self.riadky else { return 0.0 };
        let (horny, dolny) = r.riadky[self.strana[i].1];
        let koniec = r.riadky.last().map_or(0.0, |x| x.1);
        let najviac = (koniec - (H - self.stupnica.okraj_y())).max(0.0);
        let mut p = self.posun;
        if dolny - p > H - self.stupnica.okraj_y() {
            p = dolny - (H - self.stupnica.okraj_y());
        }
        if horny - p < self.stupnica.okraj_y() {
            p = horny - self.stupnica.okraj_y();
        }
        p.clamp(0.0, najviac)
    }

    fn premietni(&mut self) {
        for (i, (o, _)) in self.strana.iter().enumerate() {
            self.prvky[i].1 = Obdlznik::novy(o.x, o.y - self.posun, o.w, o.h);
        }
    }

    /// Usporiadanie (Mozaika alebo po radoch).
    pub fn usporiadanie(&self) -> Usporiadanie {
        Usporiadanie::pre(&self.stupnica)
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Rozloženie po radoch (len pri väčšom písme).
    pub fn rozlozenie_riadkov(&self) -> Option<&RozlozenieRiadkov> {
        self.riadky.as_ref()
    }

    /// Posun obrazovky nadol (body; pri Mozaike 0).
    pub fn posun(&self) -> f32 {
        self.posun
    }

    fn predvolene(&self) -> usize {
        self.prvky.iter().position(|(p, _)| *p == PrvokDomova::Pokracovat(0)).unwrap_or(0)
    }

    /// Bez počasia (pozadie okna prvého spustenia Počasia).
    pub(crate) fn zrus_pocasie(&mut self) {
        self.udaje.pocasie = crate::udalosti::PocasieDomova::Bez;
        self.verzia_pocasia = nova_verzia();
    }

    /// H36: verzia obsahu – rovnaká, kým sa nezmenia údaje (okrem času, dátumu a počasia) ani stupnica; podľa nej
    /// kreslenie pozná, že uložené kusy obrazu ešte platia. Zameranie, posun a minúta ju nemenia.
    pub fn verzia(&self) -> u64 {
        self.verzia
    }

    /// H36: verzia počasia – mení sa len so zmenou počasia (rozloženie od počasia nezávisí).
    pub fn verzia_pocasia(&self) -> u64 {
        self.verzia_pocasia
    }

    /// **H383:** počet dní predpovede v paneli Počasie (3, 5 alebo 7).
    pub fn dni_pocasia(&self) -> u8 {
        self.dni_pocasia
    }

    /// **H383:** nastaví počet dní predpovede (iný ako 3, 5, 7 = 3); vráti, či sa zmenil – vtedy nová verzia
    /// počasia (uložené kusy panela Počasie neplatia).
    pub fn nastav_dni_pocasia(&mut self, n: u8) -> bool {
        let n = platne_dni_pocasia(n);
        if n == self.dni_pocasia {
            return false;
        }
        self.dni_pocasia = n;
        self.verzia_pocasia = nova_verzia();
        true
    }

    pub fn udaje(&self) -> &UdajeDomova {
        &self.udaje
    }

    /// Prvky a ich polohy (kreslenie, skúšky).
    pub fn prvky(&self) -> &[(PrvokDomova, Obdlznik)] {
        &self.prvky
    }

    /// Zameraný prvok.
    pub fn zamerany(&self) -> PrvokDomova {
        self.prvky[self.zameranie].0
    }

    /// Rozsah prvku `i` na obrazovke (body): všetko, čo prvok nakreslí – popis, zväčšenie pri zameraní, rámik, tieň.
    /// Z toho je oblasť `Akcia::Prekresli` aj výber prvkov pri kreslení výrezu (`kreslenie::oblast`).
    pub fn rozsah(&self, i: usize) -> Obdlznik {
        let (p, o) = self.prvky[i];
        let popis = self.stupnica.popis.velkost;
        let rozsir = |o: Obdlznik, d: f32| Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d);
        let riadky = self.riadky.as_ref();
        match (p, riadky) {
            (PrvokDomova::Pocasie, _) => rozsir(o, 24.0),
            (PrvokDomova::Pokracovat(_), _) => rozsir(o, 56.0),
            // po radoch má každá ikona popis pod sebou
            (_, Some(r)) => rozsah_ikony(o, r.bunka, popis),
            (PrvokDomova::Aplikacia(_) | PrvokDomova::PridatModul, None) => {
                rozsah_ikony(o, bunka_aplikacie(&self.stupnica, 0).1, popis)
            }
            // Vypnúť – obsah zarovnaný vpravo, dlhší preklad siaha doľava
            (PrvokDomova::System(Aplikacia::Vypnut), None) => {
                Obdlznik::novy(o.x - 140.0, o.y - 16.0, o.w + 156.0, o.h + 32.0)
            }
            // ikona s popisom vpravo (Zdroje, Systém) – po susednú bunku a rámik okolo popisu
            (PrvokDomova::Zdroj(_) | PrvokDomova::System(_), None) => {
                Obdlznik::novy(o.x - 16.0, o.y - 16.0, SIRKA_POLOZKY_VEDLA, o.h + 32.0)
            }
        }
    }

    /// Zameria prvok `p` (napr. po návrate z aplikácie na jej ikonu); `Akcia::Nic`, ak na Domove nie je.
    pub fn zamer(&mut self, p: PrvokDomova) -> Akcia {
        match self.prvky.iter().position(|(q, _)| *q == p) {
            Some(i) => self.zamer_index(i),
            None => Akcia::Nic,
        }
    }

    fn zamer_index(&mut self, i: usize) -> Akcia {
        if i == self.zameranie {
            return Akcia::Nic;
        }
        let posun = self.posun_pre(i);
        if posun != self.posun {
            // obrazovka sa posunie – prekreslí sa celá
            self.zameranie = i;
            self.posun = posun;
            self.premietni();
            return Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H));
        }
        let oblast = self.rozsah(self.zameranie).spoj(&self.rozsah(i));
        self.zameranie = i;
        Akcia::Prekresli(oblast)
    }

    /// Odozva na udalosť – čo prekresliť alebo čo má systém urobiť.
    pub fn udalost(&mut self, u: Udalost) -> Akcia {
        match u {
            Udalost::Kluc(k) => self.kluc(k),
            Udalost::Minuta(cas, datum) => {
                if cas == self.udaje.cas && datum == self.udaje.datum {
                    return Akcia::Nic;
                }
                // H247: nová hodina – Počasie (H238) ukazuje najbližšie hodiny od terajšej, prekreslí sa s Dnes
                let nova_hodina = (cas.hodina, datum) != (self.udaje.cas.hodina, self.udaje.datum);
                self.udaje.cas = cas;
                self.udaje.datum = datum;
                let hodiny = self.udaje.pocasie.udaje().is_some_and(|p| !p.hodiny.is_empty());
                let pocasie = self.prvky.iter().position(|(p, _)| *p == PrvokDomova::Pocasie);
                match &self.riadky {
                    None => match pocasie.filter(|_| nova_hodina && hodiny) {
                        Some(i) => Akcia::Prekresli(panely(&self.stupnica)[1].spoj(&self.rozsah(i))),
                        None => Akcia::Prekresli(panely(&self.stupnica)[1]),
                    },
                    // po radoch: hlavička, len keď je na obrazovke
                    Some(r) if self.posun == 0.0 => {
                        Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, r.riadky[0].1))
                    }
                    Some(_) => Akcia::Nic,
                }
            }
            Udalost::Udaje(mut nove) => {
                poradie_aplikacii(&mut nove.aplikacie);
                if *nove == self.udaje {
                    return Akcia::Nic;
                }
                let predtym = self.zamerany();
                // H36: čo sa zmenilo – čas a dátum majú kusy obrazu v kľúči, počasie má vlastnú verziu
                let mut nove = nove;
                let pocasie_ine = nove.pocasie != self.udaje.pocasie;
                // H62 (A, 7. 12. 2026): porovnanie bez času, dátumu a počasia – nové údaje dočasne s nimi zo starých
                // (výmena medzi novými a starými dávala obom stranám skrížené hodnoty, takže každá iná minúta alebo
                // nové počasie zmenili verziu a zahodili všetky uložené kusy)
                let (cas, datum) = (nove.cas, nove.datum);
                (nove.cas, nove.datum) = (self.udaje.cas, self.udaje.datum);
                let pocasie = std::mem::replace(&mut nove.pocasie, self.udaje.pocasie.clone());
                let ostatne_ine = *nove != self.udaje;
                (nove.cas, nove.datum, nove.pocasie) = (cas, datum, pocasie);
                if ostatne_ine {
                    self.verzia = nova_verzia();
                }
                if pocasie_ine {
                    self.verzia_pocasia = nova_verzia();
                }
                self.udaje = *nove;
                self.rozloz(Some(predtym));
                Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
            }
            Udalost::Obrazovka(st) => {
                if st == self.stupnica {
                    return Akcia::Nic;
                }
                let predtym = self.zamerany();
                self.stupnica = st;
                self.verzia = nova_verzia();
                self.rozloz(Some(predtym));
                Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
            }
        }
    }

    /// Otvorené okno „Vypnúť?“ – `Some(true)`, keď je zameraný Vypnúť.
    pub fn potvrdenie_vypnutia(&self) -> Option<bool> {
        self.potvrdenie
    }

    fn kluc(&mut self, k: Kluc) -> Akcia {
        // okno „Vypnúť?“: vľavo a vpravo medzi Vypnúť a Zrušiť, OK, Späť alebo Domov zavrie
        if let Some(ano) = self.potvrdenie {
            let cela = Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H));
            return match k {
                Kluc::Vlavo | Kluc::Vpravo => {
                    self.potvrdenie = Some(!ano);
                    cela
                }
                Kluc::Ok => {
                    self.potvrdenie = None;
                    if ano { Akcia::Vypnut } else { cela }
                }
                Kluc::Spat | Kluc::Domov => {
                    self.potvrdenie = None;
                    cela
                }
                _ => Akcia::Nic,
            };
        }
        let obdlzniky: Vec<Obdlznik> = self.prvky.iter().map(|(_, o)| *o).collect();
        let smer = match k {
            Kluc::Hore => Some(Smer::Hore),
            Kluc::Dole => Some(Smer::Dole),
            Kluc::Vlavo => Some(Smer::Vlavo),
            Kluc::Vpravo => Some(Smer::Vpravo),
            _ => None,
        };
        if let Some(s) = smer {
            return match navigacia::dalsi(&obdlzniky, self.zameranie, s) {
                Some(i) => self.zamer_index(i),
                None => Akcia::Nic,
            };
        }
        match k {
            Kluc::Ok => match self.zamerany() {
                PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie) => Akcia::VsetkyAplikacie,
                PrvokDomova::Aplikacia(a) => Akcia::Spusti(a),
                PrvokDomova::PridatModul => Akcia::PridatModul,
                PrvokDomova::Pocasie => Akcia::Pocasie,
                PrvokDomova::Pokracovat(i) => Akcia::Pokracuj(i),
                PrvokDomova::Zdroj(d) => Akcia::OtvorZdroj(d),
                PrvokDomova::System(Aplikacia::Vypnut) => {
                    self.potvrdenie = Some(false);
                    Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
                }
                PrvokDomova::System(a) => Akcia::Spusti(a),
            },
            Kluc::Domov => {
                let p = self.predvolene();
                self.zamer_index(p)
            }
            _ => Akcia::Nic,
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::udalosti::{Cas, Datum, Meniny, Pokracovanie};

    fn udaje() -> UdajeDomova {
        let p = |n: &str| Pokracovanie { nazov: n.into(), postup: 0.5, zostava_s: 2400, nahlad: None };
        UdajeDomova {
            cas: Cas { hodina: 20, minuta: 45 },
            datum: Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 },
            meniny: vec![Meniny { krajina: "SK".into(), mena: vec!["Ondrej".into(), "Andrej".into()] }],
            pocasie: crate::udalosti::PocasieDomova::Bez,
            pokracovanie: vec![p("Svetlo nad jazerom"), p("Mestá v daždi"), p("Polárna noc")],
            zdroje: DruhZdroja::VSETKY.iter().map(|d| (*d, true)).collect(),
            aplikacie: vec![
                Aplikacia::Lyra,
                Aplikacia::ZivaTv,
                Aplikacia::Fotografie,
                Aplikacia::MedialnyServer,
                Aplikacia::WebovyPrehliadac,
                Aplikacia::Subory,
            ],
        }
    }

    fn index(d: &Domov, p: PrvokDomova) -> usize {
        d.prvky().iter().position(|(q, _)| *q == p).unwrap()
    }

    fn stlac(d: &mut Domov, k: Kluc) -> Akcia {
        d.udalost(Udalost::Kluc(k))
    }

    #[test]
    fn kazdy_prvok_je_dosiahnutelny_sipkami() {
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        for v in VelkostPisma::VSETKY {
            let d = Domov::so_stupnicou(udaje(), StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, v)));
            let o: Vec<Obdlznik> = d.prvky().iter().map(|(_, o)| *o).collect();
            let mut videny = vec![false; o.len()];
            let mut front = vec![d.zameranie];
            videny[d.zameranie] = true;
            while let Some(i) = front.pop() {
                for s in [Smer::Hore, Smer::Dole, Smer::Vlavo, Smer::Vpravo] {
                    if let Some(j) = navigacia::dalsi(&o, i, s)
                        && !videny[j]
                    {
                        videny[j] = true;
                        front.push(j);
                    }
                }
            }
            let nedosiahnute: Vec<_> =
                d.prvky().iter().zip(&videny).filter(|(_, v)| !**v).map(|(p, _)| p.0).collect();
            assert!(nedosiahnute.is_empty(), "{}: nedosiahnuteľné: {nedosiahnute:?}", v.text());
        }
    }

    #[test]
    fn po_radoch_kazdy_prvok_dosiahnutelny_a_posun_obrazovky() {
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Najvacsie));
        let mut d = Domov::so_stupnicou(udaje(), st);
        assert_eq!(d.usporiadanie(), Usporiadanie::Riadky);
        // zameranie na prvej karte Pokračovať – jej rad je celý na obrazovke
        let o = d.prvky()[d.zameranie].1;
        assert!(o.y >= st.okraj_y() && o.y + o.h <= H - st.okraj_y(), "{o:?}");
        d.zamer(PrvokDomova::Pocasie);
        assert_eq!(d.posun(), 0.0);
        // šípkou nadol sa dá prejsť až na Vypnúť; obrazovka sa cestou posunie a zameraný prvok je vždy celý viditeľný
        let mut videne = vec![d.zamerany()];
        for _ in 0..40 {
            let a = stlac(&mut d, Kluc::Dole);
            let o = d.prvky()[d.zameranie].1;
            assert!(o.y >= st.okraj_y() && o.y + o.h <= H - st.okraj_y(), "{:?} {o:?}", d.zamerany());
            if a == Akcia::Nic {
                break;
            }
            videne.push(d.zamerany());
        }
        assert!(d.posun() > 0.0, "obrazovka sa neposunula");
        assert!(videne.iter().any(|p| matches!(p, PrvokDomova::System(_))), "{videne:?}");
        // nahor späť na Počasie v hlavičke – posun 0
        for _ in 0..40 {
            if stlac(&mut d, Kluc::Hore) == Akcia::Nic {
                break;
            }
        }
        assert_eq!(d.zamerany(), PrvokDomova::Pocasie);
        assert_eq!(d.posun(), 0.0);
        // zmena stupnice na bežné písmo – Mozaika, zameranie ostane
        d.zamer(PrvokDomova::Aplikacia(Aplikacia::Fotografie));
        assert!(matches!(d.udalost(Udalost::Obrazovka(StupnicaTv::REFERENCNA)), Akcia::Prekresli(_)));
        assert_eq!(d.usporiadanie(), Usporiadanie::Mozaika);
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::Fotografie));
    }

    #[test]
    fn pohyb_zamerania_podla_rozlozenia() {
        let mut d = Domov::novy(udaje());
        assert_eq!(d.zamerany(), PrvokDomova::Pokracovat(0));
        // z veľkej karty hore do Aplikácií, potom doprava v rade
        stlac(&mut d, Kluc::Hore);
        assert!(matches!(d.zamerany(), PrvokDomova::Aplikacia(_) | PrvokDomova::PridatModul));
        // poradie LÝRA → server médií → … (rozhodnutie vlastníka 6. 12.)
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::Lyra));
        stlac(&mut d, Kluc::Vpravo);
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::MedialnyServer));
        stlac(&mut d, Kluc::Dole);
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::Subory));
        // z poslednej aplikácie v rade doprava na Počasie (pravý stĺpec; H161: Web pred Fotografiami)
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::WebovyPrehliadac));
        stlac(&mut d, Kluc::Vpravo);
        assert_eq!(d.zamerany(), PrvokDomova::Pocasie);
        // Vypnúť nie je susedom Aktualizácií (kritika A) – z Aktualizácií doprava ide na Stav krabičky alebo nič
        d.zameranie = index(&d, PrvokDomova::System(Aplikacia::Aktualizacie));
        stlac(&mut d, Kluc::Vpravo);
        assert_ne!(d.zamerany(), PrvokDomova::System(Aplikacia::Vypnut));
    }

    #[test]
    fn ok_vrati_akciu_a_domov_vrati_zameranie() {
        let mut d = Domov::novy(udaje());
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Pokracuj(0));
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::Lyra));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Spusti(Aplikacia::Lyra));
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::VsetkyAplikacie);
        // Vypnúť: najprv okno s predvoleným Zrušiť – dvojité OK nič nevypne, Späť zavrie, až Vypnúť + OK vypne
        d.zameranie = index(&d, PrvokDomova::System(Aplikacia::Vypnut));
        let cela = Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H));
        assert_eq!(stlac(&mut d, Kluc::Ok), cela);
        assert_eq!(d.potvrdenie_vypnutia(), Some(false));
        assert_eq!(stlac(&mut d, Kluc::Ok), cela);
        assert_eq!(d.potvrdenie_vypnutia(), None);
        stlac(&mut d, Kluc::Ok);
        assert_eq!(stlac(&mut d, Kluc::Spat), cela);
        assert_eq!(d.potvrdenie_vypnutia(), None);
        stlac(&mut d, Kluc::Ok);
        assert_eq!(stlac(&mut d, Kluc::Hore), Akcia::Nic, "šípky hore a dole okno ignoruje");
        stlac(&mut d, Kluc::Vlavo);
        assert_eq!(d.potvrdenie_vypnutia(), Some(true));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Vypnut);
        assert_eq!(d.potvrdenie_vypnutia(), None);
        d.zameranie = index(&d, PrvokDomova::Pocasie);
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Pocasie);
        assert!(matches!(stlac(&mut d, Kluc::Domov), Akcia::Prekresli(_)));
        assert_eq!(d.zamerany(), PrvokDomova::Pokracovat(0));
        assert_eq!(stlac(&mut d, Kluc::Domov), Akcia::Nic);
        assert_eq!(stlac(&mut d, Kluc::Spat), Akcia::Nic);
    }

    #[test]
    fn chladny_system_prekresli_len_co_sa_zmenilo() {
        let mut d = Domov::novy(udaje());
        let (c, dt) = (d.udaje().cas, d.udaje().datum);
        assert_eq!(d.udalost(Udalost::Minuta(c, dt)), Akcia::Nic);
        assert_eq!(
            d.udalost(Udalost::Minuta(Cas { hodina: 20, minuta: 46 }, dt)),
            Akcia::Prekresli(panely(d.stupnica())[1])
        );
        // pohyb zamerania prekreslí len okolie starého a nového prvku (z veľkej karty na malú ≈ 20 % plochy)
        match stlac(&mut d, Kluc::Vpravo) {
            Akcia::Prekresli(o) => assert!(o.w * o.h < 0.25 * W * H, "{o:?}"),
            a => panic!("{a:?}"),
        }
        // rovnaké údaje = nič; zmena = celá obrazovka a zameranie ostane na tom istom prvku
        let u = d.udaje().clone();
        let z = d.zamerany();
        assert_eq!(d.udalost(Udalost::Udaje(Box::new(u.clone()))), Akcia::Nic);
        let mut u2 = u;
        u2.zdroje[0].1 = false;
        assert!(matches!(d.udalost(Udalost::Udaje(Box::new(u2))), Akcia::Prekresli(_)));
        assert_eq!(d.zamerany(), z);
    }

    /// H62 (A): údaje, v ktorých sa zmenil len čas, dátum alebo počasie, nemenia verziu obsahu (uložené kusy obrazu
    /// platia ďalej); počasie mení len verziu počasia; iný obsah (zdroj) verziu zmení.
    #[test]
    fn verzia_obsahu_bez_casu_a_pocasia_h62() {
        let mut d = Domov::novy(udaje());
        let (v, vp) = (d.verzia(), d.verzia_pocasia());
        let mut u = d.udaje().clone();
        u.cas = Cas { hodina: 3, minuta: 7 };
        u.datum.den = if u.datum.den == 1 { 2 } else { 1 };
        assert!(matches!(d.udalost(Udalost::Udaje(Box::new(u.clone()))), Akcia::Prekresli(_)));
        assert_eq!((d.verzia(), d.verzia_pocasia()), (v, vp), "čas a dátum");
        assert_eq!((d.udaje().cas, d.udaje().datum), (u.cas, u.datum), "nové údaje platia");
        u.pocasie = crate::udalosti::PocasieDomova::Caka("Obec".into());
        let _ = d.udalost(Udalost::Udaje(Box::new(u.clone())));
        assert_eq!(d.verzia(), v, "počasie");
        assert_ne!(d.verzia_pocasia(), vp, "počasie má vlastnú verziu");
        assert_eq!(d.udaje().pocasie, u.pocasie);
        u.zdroje[0].1 = !u.zdroje[0].1;
        let _ = d.udalost(Udalost::Udaje(Box::new(u)));
        assert_ne!(d.verzia(), v, "iný obsah");
    }

    /// H34 (A): Filmy a seriály (doplnky LÝRY) ako aplikácia Domova – zoznam ako v `klic --tv`; dosiahnuteľná
    /// šípkami pri každej veľkosti písma, OK ju spustí, meno je v každom jazyku.
    #[test]
    fn filmy_a_serialy_z_domova() {
        use crate::texty::{Jazyk, aplikacia};
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        let mut u = udaje();
        u.aplikacie = vec![
            Aplikacia::Lyra,
            Aplikacia::ZivaTv,
            Aplikacia::FilmySerialy,
            Aplikacia::Nastavenia,
            Aplikacia::StavKrabicky,
        ];
        let filmy = PrvokDomova::Aplikacia(Aplikacia::FilmySerialy);
        for v in VelkostPisma::VSETKY {
            let mut d =
                Domov::so_stupnicou(u.clone(), StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, v)));
            // zo Živej TV doprava (Mozaika aj po radoch – v rade za ňou)
            d.zamer(PrvokDomova::Aplikacia(Aplikacia::ZivaTv));
            stlac(&mut d, Kluc::Vpravo);
            assert_eq!(d.zamerany(), filmy, "{}", v.text());
            assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Spusti(Aplikacia::FilmySerialy));
        }
        for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
            assert_ne!(aplikacia(j, Aplikacia::FilmySerialy), "?");
        }
        assert_eq!(aplikacia(Jazyk::Sk, Aplikacia::FilmySerialy), "Filmy a seriály");
    }

    #[test]
    fn nepripojeny_zdroj_a_menej_aplikacii() {
        let mut u = udaje();
        u.zdroje[1].1 = false;
        u.aplikacie.truncate(2);
        let d = Domov::novy(u);
        assert!(!d.prvky().iter().any(|(p, _)| *p == PrvokDomova::Zdroj(DruhZdroja::Karta)));
        assert!(d.prvky().iter().any(|(p, _)| *p == PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie)));
        // prvky sú v panely a v bezpečnej ploche
        // H208: v Mozaike na ploche akcie stupnice (bez orezania televízora 32 × 24 bodov)
        let (ax, ay) = (d.stupnica().akcia_x(), d.stupnica().akcia_y());
        for (p, o) in d.prvky() {
            assert!(o.x >= ax && o.x + o.w <= W - ax, "{p:?} {o:?}");
            assert!(o.y >= ay && o.y + o.h <= H - ay, "{p:?} {o:?}");
        }
    }
}

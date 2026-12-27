//! Kreslenie domovskej obrazovky TV (Domov) do plátna – obraz pre KMS (zobrazenie robí správca systému (KLÍČ)).
//!
//! Kreslí sa z modelu [`Domov`] (údaje, rozloženie a zameranie) – polohy prvkov sú tie isté ako pri pohybe
//! zamerania. Texty idú cez katalóg ([`crate::texty`]); prvky vzhľadu z `vzhlad::prvky_tv`. Pozadie je statické –
//! systém ho môže uložiť a pri zmene zamerania prekresliť len oblasť z [`crate::Akcia::Prekresli`].
//!
//! Usporiadanie podľa stupnice v modeli: Mozaika pri menšom a bežnom písme, po radoch pri väčšom a najväčšom.

use crate::domov::{
    Domov, IKONA_APLIKACIE, PANEL_APLIKACII, PANEL_DNES, PANEL_POCASIA, PRVY_BLOK, PrvokDomova, Usporiadanie,
    dva_riadky_popisu, podmenu_zdrojov_rozlozenie,
};
use crate::navigacia::Obdlznik;
use crate::pocasie::{OknoPocasia, ZameranieOkna, prvy_viditelny};
use crate::skladanie::{Kandidat, Rozsah, Skladanie};
use crate::texty::{self, Jazyk};
use crate::udalosti::{Cas, DruhZdroja, PocasieDomova};
use orchidea_pismo::{DOLE, HORE, Platno, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::ikony_aplikacii::{self, Aplikacia};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R, R_VELKE, Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, Obrazok, PozadieDomova, StavPocasia, rez_hodin, zameranie};
use orchidea_vzhlad::tema::{CLONA_OBRAZU, Tema, Vyzdoba};
use orchidea_vzhlad::znak::{self, Znak};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Ako kresliť: téma (na Domove TV len tmavé), pozadie, jazyk prostredia. Stupnicu TV má model ([`Domov`]), lebo
/// od nej závisí aj rozloženie.
#[derive(Debug, Clone, Copy)]
pub struct Vzhlad<'a> {
    pub tema: &'a Tema,
    pub pozadie: PozadieDomova,
    pub jazyk: Jazyk,
}

/// Popis dlaždice aplikácie: vlastné meno z karty v **jednom riadku** (dlhé skrátené „…“ na šírku bunky – dva
/// riadky ľubovoľného mena by sa dotýkali diakritikou), inak naše meno (môže mať dva riadky).
/// **H409:** keď dva riadky nesmú byť (`dva_riadky` – v Mozaike by druhý riadok siahal pod panel Aplikácie,
/// [`dva_riadky_popisu`]), aj naše meno v jednom riadku: celé, ak sa zmestí, inak krátke ([`kratky_popis`]).
fn popis_aplikacie(
    k: &Kreslic,
    d: &Domov,
    j: Jazyk,
    a: Aplikacia,
    bunka: f32,
    rez: Rez,
    dva_riadky: bool,
) -> String {
    match d.vlastne_meno(a) {
        Some(m) => crate::s3::detail::skrat(k, m, bunka - 8.0, rez),
        None if dva_riadky => texty::aplikacia(j, a).to_string(),
        None => kratky_popis(k, j, a, bunka - 8.0, rez),
    }
}

/// **H409:** meno aplikácie najviac na šírku `w` v jednom riadku – celé, ak sa zmestí; inak krátke meno z katalógu
/// (`texty::aplikacia_kratko` – „Stav krabičky“ → „Stav“; ikona hovorí zvyšok, ako „USB“ pri zdrojoch – H242), ak
/// sa zmestí; inak skrátené „…“.
fn kratky_popis(k: &Kreslic, j: Jazyk, a: Aplikacia, w: f32, rez: Rez) -> String {
    let cele = texty::aplikacia(j, a);
    if k.sirka(cele, rez) <= w {
        return cele.to_string();
    }
    match texty::aplikacia_kratko(j, a) {
        Some(kratke) if k.sirka(kratke, rez) <= w => kratke.to_string(),
        _ => prvky_tv::skrat_na(k, cele, w, rez),
    }
}

/// Voľné miesto medzi podnázvom dlaždice a susedným prvkom (aj jeho zväčšením a rámikom pri zameraní), body.
const VOLNO_PODNAZVU: f32 = 4.0;

/// H161 (vlastník 9. 12. 14:42): **podnázov dlaždice** aplikácie č. `i` z `Domov::prvky` – druhý riadok pod menom
/// najmenším povoleným rezom Domova (popis stupnice) v tlmenej farbe textu; zatiaľ len Živá TV („IPTV“). Vráti text
/// a ľavý okraj riadku, keď sa zmestí **v oboch stavoch dlaždice** (zameraná aj nie – pri pohybe nebliká):
///
/// - meno má jeden riadok (podnázov ide do druhého riadku popisu, ktorý rozloženie pod ikonou počíta) a podnázov
///   je v šírke bunky ako meno;
/// - riadok je v bezpečnej ploche, v rozsahu prvku (`Domov::rozsah` – prekreslenie pri pohybe), pri Mozaike vnútri
///   panela Aplikácie s okrajom 12 bodov, po radoch v páse svojho radu;
/// - nedotkne sa iného prvku: nezameraný podnázov ani zväčšeného prvku s rámikom zamerania (zameraný môže byť
///   ktorýkoľvek), zameraný podnázov ani nezameraného prvku s odstupom hrúbky rámika.
///
/// Inak `None` – pri tej veľkosti písma, rozlíšení a usporiadaní sa nekreslí (pod popis sa nezmenšuje).
pub fn podnazov_dlazdice(k: &Kreslic, d: &Domov, j: Jazyk, i: usize) -> Option<(&'static str, f32)> {
    use orchidea_vzhlad::miery::{TV_ZAMERANE_ZVACSENIE, TV_ZAMERANIE_HRUBKA, TV_ZAMERANIE_ODSTUP};
    let (PrvokDomova::Aplikacia(a), o) = *d.prvky().get(i)? else { return None };
    let text = texty::podnazov_aplikacie(j, a)?;
    let rez = d.stupnica().popis;
    let bunka = match d.rozlozenie_riadkov() {
        Some(r) => r.bunka,
        None => crate::domov::sirka_bunky_popisu(d.stupnica()),
    };
    let w = k.sirka(text, rez);
    let meno = popis_aplikacie(k, d, j, a, bunka, rez, true);
    if w > bunka - 8.0 || prvky_tv::dva_riadky_v_sirke(k, &meno, bunka - 8.0, rez).len() != 1 {
        return None;
    }
    let x = o.x + (o.w - w) / 2.0;
    let rozsah = d.rozsah(i);
    // pás radu (po radoch) alebo panel Aplikácie s okrajom 12 bodov (Mozaika)
    let (hore, dole, vlavo, vpravo) = match d.rozlozenie_riadkov() {
        Some(r) => {
            let (h, dn) = r.riadky[r.prvky[i].2];
            (h - d.posun(), dn - d.posun(), d.stupnica().okraj_x(), W - d.stupnica().okraj_x())
        }
        None => {
            let p = d.panely()[PANEL_APLIKACII];
            (p.y + 12.0, p.y + p.h - 12.0, p.x + 12.0, p.x + p.w - 12.0)
        }
    };
    let ram = TV_ZAMERANIE_ODSTUP + TV_ZAMERANIE_HRUBKA;
    for z in [false, true] {
        let zakladna = prvky_tv::zakladna_popisu(o.y, o.w, rez, z, 1);
        let (y0, y1) = (zakladna - rez.velkost, zakladna);
        let (ox, oy) = (d.stupnica().okraj_x(), d.stupnica().okraj_y());
        let vnutri = x >= vlavo.max(ox).max(rozsah.x)
            && x + w <= vpravo.min(W - ox).min(rozsah.x + rozsah.w)
            && y0 >= hore.max(oy).max(rozsah.y)
            && y1 <= dole.min(H - oy).min(rozsah.y + rozsah.h);
        if !vnutri {
            return None;
        }
        for (_, q) in d.prvky().iter().enumerate().filter(|(n, _)| *n != i).map(|(_, p)| *p) {
            // okolie iného prvku: pri nezameranom podnázve zväčšenie a rámik (ten prvok môže byť zameraný)
            let (ox, oy) = if z {
                (TV_ZAMERANIE_HRUBKA, TV_ZAMERANIE_HRUBKA)
            } else {
                (
                    q.w * (TV_ZAMERANE_ZVACSENIE - 1.0) / 2.0 + ram,
                    q.h * (TV_ZAMERANE_ZVACSENIE - 1.0) / 2.0 + ram,
                )
            };
            // a voľné miesto VOLNO_PODNAZVU okolo – podnázov tesne pri rámiku pôsobí stiesnene (skúška chce aspoň 2 body)
            let (ox, oy) = (ox + VOLNO_PODNAZVU, oy + VOLNO_PODNAZVU);
            let dotyk = x < q.x + q.w + ox && x + w > q.x - ox && y0 < q.y + q.h + oy && y1 > q.y - oy;
            if dotyk {
                return None;
            }
        }
    }
    Some((text, x))
}

/// H161: nakreslí podnázov dlaždice `i` (stav `z`), ak sa zmestí ([`podnazov_dlazdice`]) – jeden riadok textu.
fn podnazov(k: &mut Kreslic, d: &Domov, t: &Tema, j: Jazyk, i: usize, z: bool) {
    if let Some((text, x)) = podnazov_dlazdice(k, d, j, i) {
        let (o, rez) = (d.prvky()[i].1, d.stupnica().popis);
        k.text(text, x, prvky_tv::zakladna_popisu(o.y, o.w, rez, z, 1), rez, t.text_druhy);
    }
}

/// Obrázok pre pozadie 2 (atmosféra): **H394** plagát rozpozeraného titulu `i` z Kinovne (do H394 snímka z videa,
/// ktorú KLÍČ nikdy nedodal).
fn nahlad(d: &Domov, i: usize) -> Option<Obrazok<'_>> {
    d.plagat(&d.udaje().pokracovanie.get(i)?.id).map(|p| p.obrazok())
}

/// Statický podklad Domova (pozadie a pri Mozaike sklenené panely s nadpismi) – kreslí sa raz a uloží; pri zmene
/// zamerania sa výrez zloží z podkladu a uložených kusov ([`oblast`], H36) – chladný systém.
#[derive(Debug)]
pub struct Podklad {
    /// plátno celej obrazovky – pri skladaní s podkladom so značkami (kreslia sa naň chýbajúce kusy)
    k: Kreslic,
    zaklad: Vec<u32>,
    kluc: KlucPodkladu,
    /// H36: uložené kusy (prvky v stave normálny a zameraný, panel Dnes, hlavička …) pre verziu obsahu `verzia`
    kusy: Skladanie<KlucKusu>,
    verzia: u64,
}

impl Podklad {
    /// H36: koľko kusov sa pri poslednom [`oblast`] kreslilo (0 = celý výrez z pamäte) a koľko bajtov má pamäť kusov.
    pub fn meranie(&self) -> (usize, usize) {
        (self.kusy.nakreslene, self.kusy.bajty())
    }
}

/// Od čoho podklad závisí – pri zmene sa nakreslí znova.
#[derive(Debug, Clone, Copy, PartialEq)]
struct KlucPodkladu {
    tema: &'static str,
    pozadie: PozadieDomova,
    film: usize,
    jazyk: Jazyk,
    mierka: f32,
    stupnica: f32,
    /// H208: okraje obrazoviek a ozdoby rámu podľa orezania televízora
    okraje: orchidea_vzhlad::miery::OkrajeTv,
    riadky: bool,
    /// **H410:** panely Mozaiky podľa údajov – riadky Dnes, dvojriadkové popisy, počet dolných blokov
    panely: crate::domov::RozmeryMozaiky,
}

/// Film pre pozadie 2 (atmosféra): zameraná karta, inak prvá.
fn film(d: &Domov) -> usize {
    match d.zamerany() {
        PrvokDomova::Pokracovat(i) => i,
        _ => 0,
    }
}

fn kluc_podkladu(d: &Domov, v: &Vzhlad, mierka: f32) -> KlucPodkladu {
    KlucPodkladu {
        tema: v.tema.meno,
        pozadie: v.pozadie,
        // pri farebnom pozadí film nehrá rolu
        film: if v.pozadie == PozadieDomova::Atmosfera { film(d) } else { 0 },
        jazyk: v.jazyk,
        mierka,
        stupnica: d.stupnica().mierka,
        okraje: d.stupnica().okraje,
        riadky: d.usporiadanie() == Usporiadanie::Riadky,
        panely: d.rozmery(),
    }
}

/// Nakreslí statický podklad Domova v mierke `mierka` (1 = 1920 × 1080, 2 = 4K).
pub fn podklad(d: &Domov, v: &Vzhlad, mierka: f32) -> Podklad {
    let mut k = Kreslic::novy(W, H, mierka, v.tema.okolie);
    prvky_tv::pozadie_domova(&mut k, v.tema, v.pozadie, nahlad(d, film(d)), d.stupnica().okraje);
    if d.usporiadanie() == Usporiadanie::Mozaika {
        mozaika_podklad(&mut k, d, v);
    }
    let zaklad = k.p.body.clone();
    Podklad { k, zaklad, kluc: kluc_podkladu(d, v, mierka), kusy: Skladanie::default(), verzia: d.verzia() }
}

/// Domovská obrazovka TV celá v mierke `mierka` (1 = 1920 × 1080, 2 = 4K).
pub fn domov(d: &Domov, v: &Vzhlad, mierka: f32) -> Kreslic {
    let mut p = podklad(d, v, mierka);
    kresli_obsah_v(&mut p.k, d, v, &|_| true);
    p.k
}

/// H57: výrez oblasti `o` (body 1920 × 1080) z nakresleného plátna – zaokrúhlený von na celé obrazové body
/// a orezaný na plátno; vráti skutočný obdĺžnik výrezu (body) a jeho obraz.
pub fn vyrez(k: &Kreslic, o: Obdlznik) -> (Obdlznik, Platno) {
    let m = k.mierka;
    let (pw, ph) = (k.p.sirka, k.p.vyska);
    let x0 = ((o.x * m).floor().max(0.0) as usize).min(pw);
    let y0 = ((o.y * m).floor().max(0.0) as usize).min(ph);
    let x1 = (((o.x + o.w) * m).ceil().max(0.0) as usize).min(pw).max(x0);
    let y1 = (((o.y + o.h) * m).ceil().max(0.0) as usize).min(ph).max(y0);
    let mut v = Platno::nove(x1 - x0, y1 - y0, 0);
    for r in y0..y1 {
        v.body[(r - y0) * (x1 - x0)..(r - y0 + 1) * (x1 - x0)]
            .copy_from_slice(&k.p.body[r * pw + x0..r * pw + x1]);
    }
    let skutocna = Obdlznik::novy(x0 as f32 / m, y0 as f32 / m, (x1 - x0) as f32 / m, (y1 - y0) as f32 / m);
    (skutocna, v)
}

/// Prekreslí len oblasť `o` (z `Akcia::Prekresli`, body) a vráti **skutočne prekreslený obdĺžnik** (body) a jeho
/// obraz. Keď sa podklad musel nakresliť znova (iná téma, jazyk, stupnica alebo film v pozadí 2), vráti celú
/// obrazovku. Výrez je bod po bode rovnaký ako ten istý kus z [`domov`].
///
/// H36: výrez sa **skladá z uložených kusov** ([`crate::skladanie`]) – posun zamerania je kópia podkladu a dvoch
/// prvkov z pamäte; nakreslí sa len kus, ktorý v pamäti ešte nie je (prvé zameranie prvku, nová minúta, iný posun
/// obrazovky). Okno „Vypnúť?“ sa kreslí celé ako doteraz.
pub fn oblast(d: &Domov, v: &Vzhlad, p: &mut Podklad, o: Obdlznik) -> (Obdlznik, Platno) {
    let mierka = p.kluc.mierka;
    let mut o = o;
    if kluc_podkladu(d, v, mierka) != p.kluc {
        *p = podklad(d, v, mierka);
        o = Obdlznik::novy(0.0, 0.0, W, H);
    }
    if p.verzia != d.verzia() {
        p.kusy.vycisti();
        p.verzia = d.verzia();
    }
    // výrez v bodoch plátna (zaokrúhlený von)
    let (pw, ph) = (p.k.p.sirka, p.k.p.vyska);
    let x0 = ((o.x * mierka).floor().max(0.0) as usize).min(pw);
    let y0 = ((o.y * mierka).floor().max(0.0) as usize).min(ph);
    let x1 = (((o.x + o.w) * mierka).ceil().max(0.0) as usize).min(pw);
    let y1 = (((o.y + o.h) * mierka).ceil().max(0.0) as usize).min(ph);
    let vyrez = if d.potvrdenie_vypnutia().is_some() || d.podmenu_zdrojov().is_some() {
        // okno „Vypnúť?“ a H410 podmenu Zdrojov stmavia celý Domov – kreslí sa všetko ako doteraz
        p.k.p.body.copy_from_slice(&p.zaklad);
        p.kusy.platno_zmenene();
        kresli_obsah_v(&mut p.k, d, v, &|r: Obdlznik| {
            r.x < o.x + o.w && r.x + r.w > o.x && r.y < o.y + o.h && r.y + r.h > o.y
        });
        let mut vyrez = Platno::nove(x1 - x0, y1 - y0, 0);
        for r in y0..y1 {
            vyrez.body[(r - y0) * (x1 - x0)..(r - y0 + 1) * (x1 - x0)]
                .copy_from_slice(&p.k.p.body[r * pw + x0..r * pw + x1]);
        }
        vyrez
    } else {
        let zoznam = kusy(d);
        let kandidati: Vec<Kandidat<KlucKusu>> = zoznam
            .iter()
            .map(|(kus, r)| Kandidat { kluc: kluc_kusu(d, *kus), odhad: odhad(*r, mierka) })
            .collect();
        let Podklad { k, zaklad, kusy: pamat, .. } = p;
        let mut kresli = |k: &mut Kreslic, i: usize| kresli_kus(k, d, v, zoznam[i].0);
        pamat.zloz(k, zaklad, &kandidati, Rozsah { x0, y0, x1, y1 }, &mut kresli)
    };
    let skutocna = Obdlznik::novy(
        x0 as f32 / mierka,
        y0 as f32 / mierka,
        (x1 - x0) as f32 / mierka,
        (y1 - y0) as f32 / mierka,
    );
    (skutocna, vyrez)
}

/// Odhad, kam kus kreslí (obrazové body): jeho rozsah s rezervou – ak kus siaha až po okraj, skladanie prezrie celé
/// plátno.
fn odhad(r: Obdlznik, mierka: f32) -> Rozsah {
    let rezerva = 32.0;
    let bod = |x: f32| ((x * mierka).max(0.0)) as usize;
    Rozsah {
        x0: bod((r.x - rezerva).floor()),
        y0: bod((r.y - rezerva).floor()),
        x1: bod((r.x + r.w + rezerva).ceil()),
        y1: bod((r.y + r.h + rezerva).ceil()),
    }
}

/// Kus obsahu Domova – kreslí sa samostatne, v poradí z [`kusy`]; z uložených kusov sa skladá výrez (H36).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kus {
    /// Mozaika: prvok `i` z `Domov::prvky` (aplikácia, Zdroje, Vypnúť, Pridať modul, Počasie)
    Prvok { i: usize, z: bool },
    /// Mozaika: panel Dnes (hodiny, dátum, meniny)
    Dnes,
    /// po radoch: hlavička (hodiny, počasie, dátum, meniny); `z` – zamerané Počasie
    Hlavicka { z: bool },
    /// po radoch: nadpis skupiny č. `i`
    Nadpis(usize),
    /// po radoch: prvok `i` z rozloženia – celý rad je na obrazovke
    Rad { i: usize, z: bool },
    /// po radoch: prvok `i` z rozloženia – rad len naznačený (ikona či obrázok bez textu, stlmené)
    Naznaceny(usize),
    /// **H394:** Mozaika: nadpisy panela Pokračovať – H404: nadpis každého radu plagátov vľavo nad ním (s radom sa
    /// neposúva); bez plagátov nadpis a výzva
    NadpisyPlagatov,
    /// **H394:** plagát `i` radu plagátov `r` (celý s textami, vykukujúci spoza okraja len obrázok, po radoch v rade
    /// naznačenom pod okrajom obrazovky stlmený); `z` – zameraný
    Plagat { r: usize, i: usize, z: bool },
}

/// Kľúč uloženého kusu: kus a čím sa mení okrem verzie obsahu Domova a stavu v [`Kus`] – hodiny a dátum (Dnes,
/// hlavička), posun obrazovky (po radoch – polohy na obrazovke) a verzia počasia (Počasie, hlavička).
type KlucKusu = (Kus, u64, u32, u64);

fn kluc_kusu(d: &Domov, kus: Kus) -> KlucKusu {
    let (c, dt) = (d.udaje().cas, d.udaje().datum);
    let cas = (dt.rok as u64) << 40
        | (dt.mesiac as u64) << 32
        | (dt.den as u64) << 24
        | (dt.den_v_tyzdni as u64) << 16
        | (c.hodina as u64) << 8
        | c.minuta as u64;
    let (posun, pocasie) = (d.posun().to_bits(), d.verzia_pocasia());
    match kus {
        Kus::Dnes => (kus, cas, 0, 0),
        Kus::Hlavicka { .. } => (kus, cas, posun, pocasie),
        // H247: Počasie s hodinou (H238 – najbližšie hodiny od terajšej), bez minúty
        Kus::Prvok { i, .. } if d.prvky()[i].0 == PrvokDomova::Pocasie => (kus, cas >> 8, 0, pocasie),
        Kus::Prvok { .. } => (kus, 0, 0, 0),
        // H394: plagáty sa posúvajú s radom (vodorovne) a po radoch s obrazovkou (zvislo); H404: nadpisy radov
        // v Mozaike stoja vľavo nad radom (s radom sa neposúvajú – do H404 boli v hlavičke panela nad skupinou)
        Kus::NadpisyPlagatov => (kus, 0, 0, 0),
        // H394: aj či plagát titulu už je – príchod plagátu zmení len svoj kus (verzia obsahu ostáva)
        Kus::Plagat { r, i, .. } => (kus, odsun_radu(d, r), posun, u64::from(ma_plagat(d, r, i))),
        _ => (kus, 0, posun, 0),
    }
}

/// **H394:** má titul položky `i` radu `r` plagát od hostiteľa?
fn ma_plagat(d: &Domov, r: usize, i: usize) -> bool {
    d.rady_plagatov()
        .get(r)
        .and_then(|rad| crate::domov::titul(d.udaje(), rad.polozky[i]))
        .is_some_and(|t| d.plagat(&t.id).is_some())
}

/// **H394:** posun radu plagátov `r` (body) do kľúča kusu.
fn odsun_radu(d: &Domov, r: usize) -> u64 {
    d.rady_plagatov().get(r).map_or(0, |rad| u64::from(rad.odsun().to_bits()))
}

/// Kusy Domova v poradí kreslenia a ich rozsah (body) – pri Mozaike podľa neho kreslenie výrezu vyberá prvky.
fn kusy(d: &Domov) -> Vec<(Kus, Obdlznik)> {
    let mut v = Vec::new();
    let zamerany = d.zamerany();
    let index = |p: PrvokDomova| d.prvky().iter().position(|(q, _)| *q == p);
    if d.usporiadanie() == Usporiadanie::Mozaika {
        let panely = d.panely();
        let prvok = |v: &mut Vec<(Kus, Obdlznik)>, i: usize| {
            v.push((Kus::Prvok { i, z: d.prvky()[i].0 == zamerany }, d.rozsah(i)))
        };
        // H410: ikony mriežky Aplikácií – aplikácie, Zdroje, Vypnúť, Pridať modul
        for (i, (p, _)) in d.prvky().iter().enumerate() {
            if matches!(
                p,
                PrvokDomova::Aplikacia(_)
                    | PrvokDomova::Zdroje
                    | PrvokDomova::System(_)
                    | PrvokDomova::PridatModul
            ) {
                prvok(&mut v, i);
            }
        }
        v.push((Kus::Dnes, panely[PANEL_DNES]));
        if let Some(i) = index(PrvokDomova::Pocasie) {
            prvok(&mut v, i);
        }
        // H394: nadpisy dolných blokov a plagáty Kinovne (celé aj vykukujúci); H410: každý rad vo vlastnom bloku –
        // rozsah nadpisov od hornej hrany blokov po plagáty (bez plagátov celý prvý blok s výzvou)
        let hlavicka = d
            .rady_plagatov()
            .iter()
            .zip(&panely[PRVY_BLOK..])
            .map(|(rad, pk)| Obdlznik::novy(pk.x, pk.y, pk.w, rad.y - pk.y - 8.0))
            .reduce(|a, b| a.spoj(&b))
            .unwrap_or(panely[PRVY_BLOK]);
        v.push((Kus::NadpisyPlagatov, hlavicka));
        plagaty(d, &mut v, &|_| true, &|_| false);
        return v;
    }
    let Some(r) = d.rozlozenie_riadkov() else { return v };
    let posun = d.posun();
    let (yh, yd) = (d.stupnica().okraj_y(), H - d.stupnica().okraj_y());
    let cely = |rad: usize| {
        let (h, dn) = r.riadky[rad];
        h - posun >= yh - 0.5 && dn - posun <= yd + 0.5
    };
    let naznaceny = |rad: usize| {
        let (h, dn) = r.riadky[rad];
        !cely(rad) && dn - posun > yh && h - posun < H
    };
    // rozsah: pás radu cez celú šírku
    let pas = |rad: usize| {
        let (h, dn) = r.riadky[rad];
        Obdlznik::novy(0.0, h - posun - 16.0, W, dn - h + 32.0)
    };
    if cely(0) {
        v.push((Kus::Hlavicka { z: zamerany == PrvokDomova::Pocasie }, pas(0)));
    }
    for (i, (_, _, rad)) in r.nadpisy.iter().enumerate() {
        if cely(*rad) {
            v.push((Kus::Nadpis(i), pas(*rad)));
        }
    }
    for (i, (p, _, rad)) in r.prvky.iter().enumerate() {
        // H394: plagáty Kinovne kreslí `Kus::Plagat` (aj vykukujúce, ktoré nie sú prvkami)
        if p.je_plagat() {
            continue;
        }
        if cely(*rad) {
            // Počasie kreslí hlavička
            if *p != PrvokDomova::Pocasie {
                v.push((Kus::Rad { i, z: *p == zamerany }, pas(*rad)));
            }
        } else if naznaceny(*rad) && !matches!(p, PrvokDomova::PridatModul | PrvokDomova::Pocasie) {
            v.push((Kus::Naznaceny(i), pas(*rad)));
        }
    }
    plagaty(d, &mut v, &cely, &naznaceny);
    v
}

/// **H394:** kusy plagátov Kinovne – v každom rade plagáty od prvého viditeľného po vykukujúci za okrajom; po radoch
/// len v rade celom na obrazovke (`cely`) alebo naznačenom pod či nad ňou (`naznaceny`), v Mozaike vždy.
fn plagaty(
    d: &Domov,
    v: &mut Vec<(Kus, Obdlznik)>,
    cely: &dyn Fn(usize) -> bool,
    naznaceny: &dyn Fn(usize) -> bool,
) {
    let zamerany = d.zamerany();
    let mozaika = d.usporiadanie() == Usporiadanie::Mozaika;
    for (r, rad) in d.rady_plagatov().iter().enumerate() {
        if !mozaika && !cely(rad.rad) && !naznaceny(rad.rad) {
            continue;
        }
        for (i, p) in rad.polozky.iter().enumerate() {
            if rad.kresli_sa(i) {
                let z = *p == zamerany && rad.cela(i) && (mozaika || cely(rad.rad));
                v.push((Kus::Plagat { r, i, z }, d.rozsah_plagatu(r, i)));
            }
        }
    }
}

fn kresli_obsah(k: &mut Kreslic, d: &Domov, v: &Vzhlad) {
    if d.usporiadanie() == Usporiadanie::Mozaika {
        mozaika_podklad(k, d, v);
    }
    kresli_obsah_v(k, d, v, &|_| true);
}

/// Obsah Domova (bez podkladu) – len kusy, ktorých rozsah splní `vidno`; navrchu okno „Vypnúť?“, ak je otvorené.
fn kresli_obsah_v(k: &mut Kreslic, d: &Domov, v: &Vzhlad, vidno: &dyn Fn(Obdlznik) -> bool) {
    // po radoch sa kreslí všetko (okno „Vypnúť?“ stmaví celú obrazovku)
    let vsetko = d.usporiadanie() == Usporiadanie::Riadky;
    for (kus, r) in kusy(d) {
        if vsetko || vidno(r) {
            kresli_kus(k, d, v, kus);
        }
    }
    if let Some(ano) = d.potvrdenie_vypnutia() {
        potvrdenie_vypnutia(k, d, v, ano);
    }
    if let Some(i) = d.podmenu_zdrojov() {
        podmenu_zdrojov(k, d, v, i);
    }
}

/// **H410 (vlastník 24. 12. 22:39 – „keď kliknem na ikonu Zdroje, dostanem sa do podmenu, kde budú USB
/// zariadenia …“):** podmenu Zdrojov nad stmaveným Domovom – nepriehľadný panel v strede (ako okno „Vypnúť?“),
/// nadpis „Zdroje“ a zdroje pod sebou (ikona s popisom vpravo, rezom textu); nepripojené tlmené ako do H410
/// v paneli Zdroje, zameraný zdroj `i` s rámikom. Rozloženie `domov::podmenu_zdrojov_rozlozenie`.
fn podmenu_zdrojov(k: &mut Kreslic, d: &Domov, v: &Vzhlad, i: usize) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let (okno, polozky) = podmenu_zdrojov_rozlozenie(st);
    k.obdlznik_a(0.0, 0.0, W, H, 0.0, 0x000000, 150.0);
    k.obdlznik(okno.x, okno.y, okno.w, okno.h, R_VELKE, t.plocha);
    k.ram_dnu(okno.x, okno.y, okno.w, okno.h, R_VELKE, 2.0, t.okraj_silny);
    let p = st.rozmer(48.0);
    let nadpis = texty::text(j, "domov.zdroje");
    let zn = okno.y + p + HORE * st.nadpis.velkost;
    k.text(
        &crate::s3::detail::skrat(k, nadpis, okno.w - 2.0 * p, st.nadpis),
        okno.x + p,
        zn,
        st.nadpis,
        t.text,
    );
    for (n, (dz, o)) in DruhZdroja::VSETKY.iter().zip(polozky).enumerate() {
        let pripojeny = d.pripojeny(*dz);
        let najviac = o.w - o.h - 14.0 - 16.0;
        let popis = prvky_tv::skrat_na(k, texty::aplikacia(j, dz.ikona()), najviac, st.text);
        prvky_tv::polozka_vedla(k, t, dz.ikona(), &popis, o.x, o.y, o.h, st.text, n == i, !pripojeny);
    }
}

/// Okno „Vypnúť televízor?“ nad stmaveným Domovom: otázka, vysvetlenie a tlačidlá Vypnúť a Zrušiť (predvolene
/// zameraný Zrušiť – dvojité OK omylom nič nevypne).
fn potvrdenie_vypnutia(k: &mut Kreslic, d: &Domov, v: &Vzhlad, ano: bool) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let r = |b: f32| st.rozmer(b);
    k.obdlznik_a(0.0, 0.0, W, H, 0.0, 0x000000, 150.0);
    let w = r(960.0).min(W - 2.0 * st.okraj_x());
    let p = r(48.0);
    let otazka = prvky_tv::zalom(k, texty::text(j, "domov.vypnut_otazka"), w - 2.0 * p, st.nadpis);
    let popis = prvky_tv::zalom(k, texty::text(j, "domov.vypnut_popis"), w - 2.0 * p, st.text);
    let (rn, rt) = (prvky_tv::rozstup_riadkov(st.nadpis), prvky_tv::rozstup_riadkov(st.text));
    let th = r(72.0).max((orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.text.velkost + r(16.0));
    let h = 2.0 * p + otazka.len() as f32 * rn + r(16.0) + popis.len() as f32 * rt + r(32.0) + th;
    let (x, y) = ((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()));
    // nepriehľadný panel – sklo nad stmaveným obrazom by text stlmilo
    k.obdlznik(x, y, w, h, R_VELKE, t.plocha);
    k.ram_dnu(x, y, w, h, R_VELKE, 2.0, t.okraj_silny);
    let mut z = y + p + orchidea_pismo::HORE * st.nadpis.velkost;
    for riadok in &otazka {
        k.text(riadok, x + p, z, st.nadpis, t.text);
        z += rn;
    }
    z += r(16.0) - rn + rt + (orchidea_pismo::HORE - 1.0) * (st.text.velkost - st.nadpis.velkost);
    for riadok in &popis {
        k.text(riadok, x + p, z, st.text, t.text_druhy);
        z += rt;
    }
    let ty = y + h - p - th;
    let mut tx = x + p;
    for (i, kl) in ["domov.vypnut_ano", "domov.vypnut_nie"].iter().enumerate() {
        let s = texty::text(j, kl);
        let tw = k.sirka(s, st.text) + r(64.0);
        let zamerany = (i == 0) == ano;
        let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
        k.obdlznik(tx, ty, tw, th, th / 2.0, fill);
        k.text_v_strede(s, tx, tw, zakladna_v_strede(ty, th, st.text), st.text, t.text);
        if zamerany {
            zameranie(k, t, tx, ty, tw, th, th / 2.0);
        }
        tx += tw + r(24.0);
    }
}

/// Podklad Mozaiky: sklenené panely s nadpismi.
fn mozaika_podklad(k: &mut Kreslic, d: &Domov, v: &Vzhlad) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    // H394: nadpisy dolných blokov kreslí `Kus::NadpisyPlagatov` (podľa skupín Kinovne); H410: panely Zdroje
    // a Systém sú preč
    for (i, p) in d.panely().iter().enumerate() {
        // H383: Počasie má vlastnú kartu v štýle ORCHIDEA (hlboká modrá, perlový lem)
        if i == PANEL_POCASIA {
            karta_pocasia(k, t, *p, st.text);
            continue;
        }
        // H453: nadpis bloku rezom `rez_nadpisu_bloku` (20 bodov pri referencii; do H453 text stupnice)
        let n = (i == PANEL_APLIKACII).then(|| texty::text(j, "domov.aplikacie"));
        prvky_tv::panel(k, t, p.x, p.y, p.w, p.h, n, crate::domov::rez_nadpisu_bloku(st));
    }
    // H174, H201: ozdoba výzdoby (vianočná vetvička, kvitnúca halúzka, slnko …) cez pravý horný roh panela
    // Aplikácie (v podklade – kreslí sa raz)
    if t.vyzdoba != Vyzdoba::Ziadna {
        let (pravy, horny) = crate::domov::roh_ozdoby(d.stupnica());
        orchidea_vzhlad::ozdoby::ozdoba_domova(k, t, pravy, horny);
    }
}

/// Nakreslí jeden kus Domova (poloha a stav z modelu).
fn kresli_kus(k: &mut Kreslic, d: &Domov, v: &Vzhlad, kus: Kus) {
    if d.usporiadanie() == Usporiadanie::Mozaika {
        kresli_kus_mozaiky(k, d, v, kus);
    } else {
        kresli_kus_radov(k, d, v, kus);
    }
}

fn kresli_kus_mozaiky(k: &mut Kreslic, d: &Domov, v: &Vzhlad, kus: Kus) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let u = d.udaje();
    let panely = d.panely();
    let (dn, po) = (panely[PANEL_DNES], panely[PANEL_POCASIA]);
    let bunka_popisu = crate::domov::sirka_bunky_popisu(d.stupnica());
    let dva = d.rozmery().dva_riadky_popisov;
    match kus {
        Kus::Prvok { i, z } => {
            let (p, o) = d.prvky()[i];
            match p {
                PrvokDomova::Aplikacia(a) => {
                    // vlastné meno a ikona z karty vlastníka (`Domov::nastav_dlazdicu`), inak naše; H409: dva riadky
                    // len keď sa druhý zmestí do panela Aplikácie
                    // H410: pri piatich stĺpcoch smie popis siahať po 2 body od susednej bunky (šírka bunky − 4;
                    // „Nastavenia“ pri väčšom písme) – `bunka_popisu`
                    let popis =
                        popis_aplikacie(k, d, j, a, bunka_popisu, st.popis, dva_riadky_popisu(st, dva, o));
                    let ikona = d.ikona_aplikacie(a);
                    prvky_tv::aplikacia_s_ikonou(
                        k,
                        t,
                        a,
                        ikona,
                        &popis,
                        o.x,
                        o.y,
                        o.w,
                        bunka_popisu,
                        st.popis,
                        z,
                        None,
                    );
                    podnazov(k, d, t, j, i, z);
                }
                // H410: Zdroje a Vypnúť – ikony ako aplikácie (do H410 položky v paneloch Zdroje a Systém)
                PrvokDomova::Zdroje | PrvokDomova::System(_) => {
                    let a = match p {
                        PrvokDomova::System(a) => a,
                        _ => Aplikacia::Zdroje,
                    };
                    let popis = if dva_riadky_popisu(st, dva, o) {
                        texty::aplikacia(j, a).to_string()
                    } else {
                        kratky_popis(k, j, a, bunka_popisu - 8.0, st.popis)
                    };
                    prvky_tv::aplikacia_s_ikonou(
                        k,
                        t,
                        a,
                        None,
                        &popis,
                        o.x,
                        o.y,
                        o.w,
                        bunka_popisu,
                        st.popis,
                        z,
                        None,
                    );
                }
                PrvokDomova::PridatModul => {
                    pridat_modul(k, t, st, j, (o, bunka_popisu), z, dva_riadky_popisu(st, dva, o))
                }
                PrvokDomova::Pocasie => {
                    pocasie(k, t, st, j, (&u.pocasie, z), po, usize::from(d.dni_pocasia()));
                    if z {
                        zameranie(k, t, po.x, po.y, po.w, po.h, 24.0);
                    }
                }
                // H394: plagáty Kinovne kreslí `Kus::Plagat`
                PrvokDomova::Pokracovat(_) | PrvokDomova::Novinka(_) => {}
            }
        }
        // Dnes (prekreslí sa raz za minútu). H238 (vlastník 12. 12. 11:14): hodiny na ~1/3, dátum v tom istom riadku,
        // meniny pod nimi; orchidea vpravo vo výške hodín – panel je nízky (`miery::vyska_dnes`)
        // H253 (vlastník 12. 12. skúška 16:22–17:40: „texty v ňom trochu väčšie“): hodiny × `HODINY_DNES` (0,48 →
        // 0,56), dátum a meniny rezom textu namiesto popisu (`miery::rez_dnes`)
        Kus::Dnes => {
            let hodiny = rez_hodin(st, orchidea_vzhlad::miery::HODINY_DNES);
            let rd = orchidea_vzhlad::miery::rez_dnes(st);
            let zb = dn.y + 16.0 + HORE * hodiny.velkost;
            let zm = dn.y + dn.h - 14.0 + DOLE * rd.velkost;
            let s = (hodiny.velkost * 1.4).round();
            let xo = dn.x + dn.w - 32.0 - s;
            znak::kresli(k, Znak::Orchidea, t, xo, zb - hodiny.velkost / 2.0 - s / 2.0, s);
            let x1 = k.cisla(&cas(u.cas), dn.x + 32.0, zb, hodiny, t.text) + 20.0;
            let datum = texty::datum(j, u.datum);
            // dlhý dátum (napr. „pondelok 30. novembra“), ktorý sa rezom textu nezmestí – rezom popisu ako do H253
            let wd = xo - 16.0 - x1;
            let rdat = if k.sirka(&datum, rd) <= wd { rd } else { st.popis };
            let datum = crate::s3::detail::skrat(k, &datum, wd, rdat);
            k.text(&datum, x1, zb, rdat, t.text);
            let sirka = crate::domov::sirka_riadku_dnes(st);
            let riadkov = d.rozmery().riadky_dnes;
            riadky_pod_hodinami(k, d, v, (dn.x + 32.0, zm, sirka), ((rd, st.popis), riadkov - 1));
        }
        Kus::NadpisyPlagatov => nadpisy_plagatov(k, d, v),
        Kus::Plagat { r, i, z } => kresli_plagat(k, d, v, r, i, z, false),
        _ => {}
    }
}

/// **H410 (vlastník 24. 12. 22:39 – „Veselé Vianoce · Meniny: Ada…“ je chyba: blok sa rozšíri na 3 riadky
/// a v treťom budú všetky meniny):** riadky pod hodinami panela Dnes (Mozaika) či pod dátumom (po radoch) –
/// `(x, zakladna_posledneho, sirka)`, rez a počet riadkov z rozloženia. Riadky z `domov::riadky_menin` s pozdravom
/// vzhľadu (téma ho má v ten deň) – pozdrav farbou pozdravu, meniny tlmene. Menej riadkov ako miesta (iná téma
/// bez pozdravu) – v strede voľných riadkov; viac (nemalo by sa stať – rozloženie počíta s pozdravom vždy) –
/// posledný riadok skrátený „…“.
fn riadky_pod_hodinami(
    k: &mut Kreslic,
    d: &Domov,
    v: &Vzhlad,
    (x, z_posledny, sirka): (f32, f32, f32),
    ((rez, mensi), miesta): ((Rez, Rez), u8),
) {
    let (t, j) = (v.tema, v.jazyk);
    let u = d.udaje();
    let krok = match d.rozlozenie_riadkov() {
        Some(_) => d.stupnica().rozmer(16.0) + rez.velkost,
        None => (HORE - DOLE) * rez.velkost + 6.0,
    };
    let miesta = usize::from(miesta.max(1));
    let pozdrav = crate::vianoce::pozdrav_v_teme(t, u.datum).map(|p| texty::text(j, p));
    let mut riadky = crate::domov::riadky_menin(k, j, pozdrav, &u.meniny, sirka, (rez, mensi));
    if riadky.len() > miesta {
        let zvysok: Vec<String> = riadky
            .drain(miesta - 1..)
            .filter_map(|r| r.text.or(r.pozdrav))
            .map(|s| s.trim().to_string())
            .collect();
        let text = prvky_tv::skrat_na(k, &zvysok.join(" · "), sirka, rez);
        riadky.push(crate::domov::RiadokMenin { pozdrav: None, text: Some(text), mensi: false });
    }
    let z_prvy = z_posledny - (miesta - 1) as f32 * krok + (miesta - riadky.len()) as f32 * krok / 2.0;
    for (i, r) in riadky.iter().enumerate() {
        let z = z_prvy + i as f32 * krok;
        let mut xx = x;
        if let Some(p) = &r.pozdrav {
            let p = prvky_tv::skrat_na(k, p, sirka, rez);
            xx = k.text(&p, xx, z, rez, farba_pozdravu(t));
        }
        if let Some(m) = &r.text {
            // menší rez na tej istej základnej čiare (dolné ťahy ostanú v riadku)
            let rr = if r.mensi { mensi } else { rez };
            let m = prvky_tv::skrat_na(k, m, (x + sirka - xx).max(0.0), rr);
            k.text(&m, xx, z, rr, t.text_druhy);
        }
    }
}

/// **H394:** nadpisy panela Pokračovať (Mozaika); bez plagátov nadpis „Pokračovať v sledovaní“ a výzva. **H404
/// (vlastník 24. 12.):** každý rad (Pokračovať v sledovaní, pod ním Novo pridané) má nadpis vľavo nad svojimi
/// plagátmi – pri posune radu stojí; dlhší ako rad sa skráti „…“ (aspoň tri znaky), inak sa nekreslí.
fn nadpisy_plagatov(k: &mut Kreslic, d: &Domov, v: &Vzhlad) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let p = d.panely()[PRVY_BLOK];
    // H453: nadpisy blokov rezom `rez_nadpisu_bloku` (do H453 text stupnice)
    let rn = crate::domov::rez_nadpisu_bloku(st);
    let zaklad = p.y + 32.0 + rn.velkost;
    if d.rady_plagatov().is_empty() {
        k.text(texty::text(j, crate::domov::NADPIS_POKRACOVANIA), p.x + 32.0, zaklad, rn, t.text);
        // výzva – čo sa tu ukáže (nič technické); dlhšia sa zalomí, riadky mimo panela sa vynechajú
        let mut z = zaklad + rn.velkost * 0.6 + prvky_tv::rozstup_riadkov(st.popis);
        for riadok in prvky_tv::zalom(k, texty::text(j, "domov.pokracovat_prazdne"), p.w - 64.0, st.popis) {
            if z > p.y + p.h - 16.0 {
                break;
            }
            k.text(&riadok, p.x + 32.0, z, st.popis, t.text_druhy);
            z += prvky_tv::rozstup_riadkov(st.popis);
        }
        return;
    }
    for rad in d.rady_plagatov() {
        let (Some(zaklad), Some(&(kluc, _))) = (rad.zaklad_nadpisov, rad.skupiny.first()) else { continue };
        let miesto = rad.po - rad.od;
        let text = prvky_tv::skrat_na(k, texty::text(j, kluc), miesto, rn);
        if k.sirka(&text, rn) <= miesto && miesto >= 3.0 * rn.velkost {
            k.text(&text, rad.od, zaklad, rn, t.text);
        }
    }
}

/// **H394:** plagát `i` radu `r` – karta ako v Kinovni (plagát 2 : 3, priebeh, štítky zamknuté a chýba, zameraný
/// o 5 % väčší s rámikom), pod ním názov a rok či diel. Vykukujúci spoza okraja a plagát v rade naznačenom pod
/// okrajom obrazovky len obrázok; orezané na viditeľnú šírku radu. **H404:** plagát najviac na polovicu Kinovne,
/// názov a rok či diel rezmi radu (`RadPlagatov::rez_nazvu` – Mozaika rezy mriežky Kinovne, po radoch popis); štítky
/// a názov na plagáte bez obrázka rezom podnázvu (na malom plagáte sa kreslia, len keď sa zmestia).
fn kresli_plagat(k: &mut Kreslic, d: &Domov, v: &Vzhlad, r: usize, i: usize, z: bool, naznaceny: bool) {
    let (t, j) = (v.tema, v.jazyk);
    let Some(rad) = d.rady_plagatov().get(r) else { return };
    let Some(ti) = crate::domov::titul(d.udaje(), rad.polozky[i]) else { return };
    let posun = if d.usporiadanie() == Usporiadanie::Riadky { d.posun() } else { 0.0 };
    let o = rad.karta(i);
    let o = crate::s3::plagat::na_cele_body(Obdlznik::novy(o.x, o.y - posun, o.w, o.h), k.mierka);
    let (pw, ph) = ((o.w * k.mierka).round() as usize, (o.h * k.mierka).round() as usize);
    // orezanie: vykukujúci plagát končí na okraji radu (v Mozaike vnútri panela)
    let orez = k.orez();
    let (a0, b0, a1, b1) = orez.unwrap_or((0, 0, k.p.sirka, k.p.vyska));
    let x1 = ((rad.orez_po * k.mierka).floor().max(0.0) as usize).min(a1);
    k.nastav_orez(Some((a0, b0, x1.max(a0), b1)));
    let cela = rad.cela(i);
    d.s_plagatom(&ti.id, pw, ph, |obraz| {
        if naznaceny || !cela {
            match obraz {
                Some(ob) => k.obraz(ob.body, ob.w, ob.h, o.x, o.y, o.w, o.h, R_VELKE),
                None => k.obdlznik_s_prechodom(
                    o.x,
                    o.y,
                    o.w,
                    o.h,
                    R_VELKE,
                    zmiesaj(t.plocha_vyssia, t.akcent, 30),
                    t.plocha,
                ),
            }
            if naznaceny {
                k.obdlznik_a(o.x - 8.0, o.y - 8.0, o.w + 16.0, o.h + 16.0, R_VELKE, 0x000000, 150.0);
            }
            return;
        }
        let mut stitky: Vec<&str> = Vec::new();
        if ti.zamknute {
            stitky.push(texty::text(j, "s3.polozka.zamknute"));
        }
        if !ti.dostupne {
            stitky.push(texty::text(j, "s3.polozka.chyba"));
        }
        let sx = rad.stlpec_x(i);
        let (rn, rp) = (rad.rez_nazvu, rad.rez_podnazvu);
        // jeden riadok názvu – dlhší skrátený „…“ (dva riadky by sa do panela nezmestili)
        // H410 (vlastník 23:10 – menšie medzery, názvy celé): v Mozaike text siaha aj do medzery k susedom (medzi
        // textami susedných stĺpcov ostane 12 bodov – texty sa nečítajú ako jeden riadok); po radoch nie (stĺpec je
        // širší ako plagát a krajný text by siahal za plochu grafiky)
        let rozsir = if d.usporiadanie() == Usporiadanie::Mozaika {
            ((crate::domov::medzera_plagatov(rad.karta_w) - 12.0) / 2.0).max(0.0)
        } else {
            0.0
        };
        let nazov = if rad.riadkov_nazvu == 1 {
            prvky_tv::skrat_na(k, &ti.nazov, rad.stlpec_w + 2.0 * rozsir, rn)
        } else {
            ti.nazov.clone()
        };
        let karta = prvky_tv::KartaPlagatu {
            obraz,
            nazov: &nazov,
            podnazov: ti.podnazov.as_deref().filter(|_| rad.podnazov),
            priebeh: ti.priebeh,
            stitky: [stitky.first().copied(), stitky.get(1).copied()],
            tlmena: !ti.dostupne,
        };
        let (tx, tw) = (sx - rozsir, rad.stlpec_w + 2.0 * rozsir);
        let texty = prvky_tv::TextyKarty { nazov: rn, podnazov: rp, x: tx, w: tw };
        prvky_tv::karta_plagatu_v_stlpci(
            k,
            t,
            &karta,
            (o.x, o.y, o.w, o.h),
            rp,
            texty,
            z,
            rad.riadkov_nazvu == 0,
        );
    });
    k.nastav_orez(orez);
}

/// Usporiadanie po radoch (väčšie písmo): hlavička, nadpisy skupín a prvky; rad, ktorý nie je celý v bezpečnej
/// ploche (nad ňou aj pod ňou), je len naznačený (ikony a obrázky bez textu, stlmené) – obsah pokračuje.
fn kresli_kus_radov(k: &mut Kreslic, d: &Domov, v: &Vzhlad, kus: Kus) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let Some(r) = d.rozlozenie_riadkov() else { return };
    let (u, posun) = (d.udaje(), d.posun());
    match kus {
        Kus::Hlavicka { z } => {
            k.cisla(&cas(u.cas), st.okraj_x(), r.zaklad_hodin - posun, rez_hodin(st, 1.5), t.text);
            let po = r.pocasie;
            let dni = usize::from(d.dni_pocasia());
            let pv = Obdlznik::novy(po.x, po.y - posun, po.w, po.h);
            pocasie_v_hlavicke(k, t, st, j, (&u.pocasie, z), pv, dni);
            if z {
                zameranie(k, t, po.x - 12.0, po.y - posun - 8.0, po.w + 12.0, po.h + 8.0, R_VELKE);
            }
            k.text(&texty::datum(j, u.datum), st.okraj_x(), r.zaklad_datumu - posun, st.text, t.text);
            // H174: s pozdravom celá šírka bezpečnej plochy (riadok menín je vždy pod blokom počasia); H410: aj bez
            // pozdravu (riadky sú pod blokom počasia – celá šírka je voľná; skôr len po blok počasia) a všetky meniny
            // celé v `riadkov_menin` riadkoch
            let sirka = W - 2.0 * st.okraj_x();
            let posledny = r.zaklad_menin - posun
                + f32::from(r.riadkov_menin.max(1) - 1) * (st.rozmer(16.0) + st.popis.velkost);
            riadky_pod_hodinami(
                k,
                d,
                v,
                (st.okraj_x(), posledny, sirka),
                ((st.popis, st.popis), r.riadkov_menin),
            );
            if let Some(p) = u.pocasie.udaje() {
                // H453: bez obce len zdroj
                let zdroj = match p.obec.trim() {
                    "" => texty::text(j, "pocasie.zdroj_kratko").to_string(),
                    o => format!("{o} · {}", texty::text(j, "pocasie.zdroj_kratko")),
                };
                k.text(&zdroj, st.okraj_x(), r.zaklad_zdroja - posun, st.popis, t.text_druhy);
            }
        }
        Kus::Nadpis(i) => {
            let (tx, z, _) = r.nadpisy[i];
            k.text(texty::text(j, tx), st.okraj_x(), z - posun, st.text, t.text);
        }
        Kus::Rad { i, z } => {
            let (p, o, _) = r.prvky[i];
            let o = Obdlznik::novy(o.x, o.y - posun, o.w, o.h);
            match p {
                PrvokDomova::Pocasie => {}
                PrvokDomova::Aplikacia(a) | PrvokDomova::System(a) => {
                    // vlastné meno a ikona z karty vlastníka (len aplikácie, nie Systém)
                    let vlastna = matches!(p, PrvokDomova::Aplikacia(_));
                    let popis = if vlastna {
                        popis_aplikacie(k, d, j, a, r.bunka, st.popis, true)
                    } else {
                        texty::aplikacia(j, a).to_string()
                    };
                    let ikona = vlastna.then(|| d.ikona_aplikacie(a)).flatten();
                    prvky_tv::aplikacia_s_ikonou(
                        k, t, a, ikona, &popis, o.x, o.y, o.w, r.bunka, st.popis, z, None,
                    );
                    if vlastna {
                        podnazov(k, d, t, j, i, z);
                    }
                }
                // H410: ikona Zdroje (podmenu so zdrojmi)
                PrvokDomova::Zdroje => {
                    let popis = texty::aplikacia(j, Aplikacia::Zdroje);
                    prvky_tv::aplikacia(
                        k,
                        t,
                        Aplikacia::Zdroje,
                        popis,
                        o.x,
                        o.y,
                        o.w,
                        r.bunka,
                        st.popis,
                        z,
                        None,
                    );
                }
                PrvokDomova::PridatModul => pridat_modul(k, t, st, j, (o, r.bunka), z, true),
                // H394: plagáty Kinovne kreslí `Kus::Plagat`
                PrvokDomova::Pokracovat(_) | PrvokDomova::Novinka(_) => {}
            }
        }
        Kus::Naznaceny(i) => {
            let (p, o, _) = r.prvky[i];
            let o = Obdlznik::novy(o.x, o.y - posun, o.w, o.h);
            match p {
                PrvokDomova::Aplikacia(a) => match d.ikona_aplikacie(a) {
                    Some(i) => ikony_aplikacii::kresli_obraz(k, a, i.body, i.w, i.h, o.x, o.y, o.w, false),
                    None => ikony_aplikacii::kresli(k, a, o.x, o.y, o.w, false),
                },
                PrvokDomova::System(a) => ikony_aplikacii::kresli(k, a, o.x, o.y, o.w, false),
                PrvokDomova::Zdroje => ikony_aplikacii::kresli(k, Aplikacia::Zdroje, o.x, o.y, o.w, false),
                PrvokDomova::Pokracovat(_)
                | PrvokDomova::Novinka(_)
                | PrvokDomova::PridatModul
                | PrvokDomova::Pocasie => return,
            }
            k.obdlznik_a(o.x - 8.0, o.y - 8.0, o.w + 16.0, o.h + 16.0, R_VELKE, 0x000000, 150.0);
        }
        // H394: plagát – v rade celom na obrazovke s textami, v naznačenom len obrázok (stlmený)
        Kus::Plagat { r: ri, i, z } => {
            let Some(rad) = d.rady_plagatov().get(ri) else { return };
            let (h, dn) = r.riadky[rad.rad];
            let (yh, yd) = (st.okraj_y(), H - st.okraj_y());
            let cely = h - posun >= yh - 0.5 && dn - posun <= yd + 0.5;
            kresli_plagat(k, d, v, ri, i, z, !cely);
        }
        _ => {}
    }
}

/// Počasie v hlavičke (po radoch): symbol, teplota, stav, potom dni predpovede, koľko sa zmestí do šírky bloku.
/// **H383:** ikony z 29 druhov podľa kódu WMO; dní najviac `dni` (Nastavenia → Počasie na Domove). **H453:** `z` –
/// blok je zameraný (bez zadanej obce len vtedy riadok s výzvou – [`bez_obce`]).
#[allow(clippy::too_many_arguments)]
fn pocasie_v_hlavicke(
    k: &mut Kreslic,
    t: &Tema,
    st: &StupnicaTv,
    j: Jazyk,
    (p, z): (&PocasieDomova, bool),
    po: Obdlznik,
    dni: usize,
) {
    let r = |b: f32| st.rozmer(b);
    let ik = r(80.0);
    let tz = po.y + r(8.0) + st.nadpis.velkost;
    let Some(p) = p.udaje() else {
        // H453: bez obce ani ikona (nepôsobí ako chyba či zamračené počasie)
        let tx = if bez_obce(p) { po.x } else { po.x + ik + r(16.0) };
        if !bez_obce(p) {
            prvky_tv::pocasie(k, StavPocasia::Zamracene, po.x, po.y + r(4.0), ik, t.text_druhy, t.text_druhy);
        }
        k.text(texty::text(j, "pocasie.nadpis"), tx, tz, st.nadpis, t.text);
        if let Some(s) = popis_bez_udajov(k, j, (p, z), po.x + po.w - tx, st.popis) {
            k.text(&s, tx, tz + st.popis.velkost + r(16.0), st.popis, t.text_druhy);
        }
        return;
    };
    // H238: farebné symboly ako v Mozaike; H383: ikona podľa kódu WMO a dňa či noci
    let ikona = crate::ikony_pocasia::ikona(p.kod, p.stav, p.je_den);
    crate::ikony_pocasia::kresli(k, t, ikona, po.x, po.y + r(4.0), ik);
    let tx = po.x + ik + r(16.0);
    let x1 = k.cisla(&texty::teplota(p.teplota_c), tx, tz, st.nadpis, t.text);
    let popis = match texty::popis_ikony(j, ikona) {
        "" => texty::stav_pocasia(j, p.stav),
        s => s,
    };
    let x2 = k.text(popis, tx, tz + st.popis.velkost + r(16.0), st.popis, t.text_druhy);
    let mut x = x1.max(x2) + r(40.0);
    let koniec = po.x + po.w;
    for den in p.predpoved.iter().take(dni) {
        let (dt, tt) = (texty::den_kratko(j, den.den_v_tyzdni), texty::teploty(den.max_c, den.min_c));
        let w = k.sirka(dt, st.popis).max(k.sirka_cisel(&tt, st.popis)).max(r(52.0));
        if x + w > koniec {
            break;
        }
        k.text(dt, x, po.y + st.popis.velkost, st.popis, t.text_druhy);
        let ikona = crate::ikony_pocasia::ikona(den.kod, den.stav, Some(true));
        crate::ikony_pocasia::kresli(k, t, ikona, x - r(4.0), po.y + st.popis.velkost + r(8.0), r(52.0));
        k.cisla(&tt, x, po.y + st.popis.velkost + r(64.0) + st.popis.velkost, st.popis, t.text);
        x += w + r(28.0);
    }
}

/// Miesto na ďalší modul (prerušovaný rámik s plusom).
#[allow(clippy::too_many_arguments)]
/// H410: `dva` – smie mať popis dva riadky (Mozaika: druhý riadok v paneli Aplikácie, `domov::dva_riadky_popisu`);
/// inak jeden riadok, dlhší skrátený „…“.
fn pridat_modul(
    k: &mut Kreslic,
    t: &Tema,
    st: &StupnicaTv,
    j: Jazyk,
    (o, bunka): (Obdlznik, f32),
    z: bool,
    dva: bool,
) {
    let (x, y, s, okraj) = (o.x, o.y, o.w, 8.0 * o.w / IKONA_APLIKACIE);
    k.ram_dnu(x + okraj, y + okraj, s - 2.0 * okraj, s - 2.0 * okraj, s * 0.22, 3.0, t.okraj_silny);
    let plus = 48.0 * s / IKONA_APLIKACIE;
    k.ikona(
        Ikona::Plus,
        x + (s - plus) / 2.0,
        y + (s - plus) / 2.0,
        plus,
        if z { t.text } else { t.text_druhy },
    );
    if z {
        zameranie(k, t, x, y, s, s, s * 0.24);
    }
    let popis = texty::text(j, "domov.pridat_modul");
    let riadky = if dva {
        prvky_tv::dva_riadky(k, popis, bunka - 8.0, st.popis)
    } else {
        vec![prvky_tv::skrat_na(k, popis, bunka - 8.0, st.popis)]
    };
    for (i, r) in riadky.iter().enumerate() {
        let sw = k.sirka(r, st.popis);
        let zakladna =
            y + s + st.popis.velkost + if z { 28.0 } else { 20.0 } + i as f32 * (st.popis.velkost + 12.0);
        k.text(r, x + (s - sw) / 2.0, zakladna, st.popis, if z { t.text } else { t.text_druhy });
    }
}

/// Panel Počasie: teraz + 3 dni a zdroj, alebo výzva na zadanie miesta (nič sa neposiela).
/// Riadok pod nadpisom Počasia bez údajov: obec a čakanie na údaje. **H453 (vlastník 25. 12. 15:07 – riadok s obcou
/// sa skryje, keď obec nie je zadaná, a počasie sa vtedy nekreslí ako chyba):** bez obce riadok nie je – výzva
/// „nastaví sa výberom miesta“ len pri zameranom bloku (`z`), aby bolo jasné, čo urobí OK.
fn popis_bez_udajov(
    k: &Kreslic,
    j: Jazyk,
    (p, z): (&PocasieDomova, bool),
    w: f32,
    rez: orchidea_vzhlad::miery::Rez,
) -> Option<String> {
    match p {
        PocasieDomova::Caka(obec) if !obec.trim().is_empty() => {
            let caka = texty::text(j, "pocasie.caka");
            let s = format!("{} · {caka}", obec.trim());
            Some(if k.sirka(&s, rez) <= w { s } else { caka.to_string() })
        }
        PocasieDomova::Caka(_) => Some(texty::text(j, "pocasie.caka").to_string()),
        _ => z.then(|| prvky_tv::skrat_na(k, texty::text(j, "pocasie.nastavit"), w, rez)),
    }
}

/// **H453:** obec pre počasie nie je zadaná – blok Počasie bez ikony a bez riadku s obcou (nie ako chyba).
pub fn bez_obce(p: &PocasieDomova) -> bool {
    matches!(p, PocasieDomova::Bez)
}

/// **H383 (vlastník 23. 12. 2026 – „taký krásny názov a taká nepekná grafická verzia počasia“):** farby karty
/// Počasie v štýle ORCHIDEA – tmavé témy hlboká modrá zo štartovacieho obrázka „Nočná orchidea“ s perlovým lemom
/// a mätovým akcentom, svetlé témy perlová karta, vysoký kontrast panel témy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FarbyKartyPocasia {
    /// prechod podkladu karty (ľavý horný → pravý dolný roh); pri vysokom kontraste `None` (panel témy)
    pub podklad: Option<(u32, u32)>,
    /// plocha pre výpočet kontrastu textu (najsvetlejšia časť podkladu v tmavej karte, najtmavšia vo svetlej)
    pub plocha: u32,
    pub text: u32,
    pub text_druhy: u32,
    /// mätový akcent (obec, deliaca čiara)
    pub akcent: u32,
}

/// Farby karty Počasie v téme `t`.
pub fn farby_karty_pocasia(t: &Tema) -> FarbyKartyPocasia {
    if t.vysoky_kontrast {
        return FarbyKartyPocasia {
            podklad: None,
            plocha: t.plocha,
            text: t.text,
            text_druhy: t.text_druhy,
            akcent: t.text,
        };
    }
    if t.tmava {
        FarbyKartyPocasia {
            podklad: Some((0x1D3254, 0x0A1424)),
            plocha: 0x1D3254,
            text: 0xF2F5FA,
            text_druhy: 0xAAC0CC,
            akcent: 0x9EE6B0,
        }
    } else {
        FarbyKartyPocasia {
            podklad: Some((0xFFFFFF, 0xE4ECF6)),
            plocha: 0xE4ECF6,
            text: 0x15203A,
            text_druhy: 0x445269,
            akcent: 0x1E6B4A,
        }
    }
}

/// **H383:** podklad karty Počasie (kreslí sa raz v podklade Mozaiky – mení sa len s témou): tieň, prechod hlbokej
/// modrej, jemná žiara vľavo hore a perlový lem; žiadny „okienkový“ rám.
pub(crate) fn karta_pocasia(k: &mut Kreslic, t: &Tema, p: Obdlznik, rez: Rez) {
    let f = farby_karty_pocasia(t);
    let Some((f1, f2)) = f.podklad else {
        prvky_tv::panel(k, t, p.x, p.y, p.w, p.h, None, rez);
        return;
    };
    let r = 28.0;
    k.tien_mimo(p.x, p.y, p.w, p.h, r, 12.0, 30.0, if t.tmava { 110 } else { 45 });
    k.obdlznik_s_prechodom(p.x, p.y, p.w, p.h, r, f1, f2);
    // mäkká žiara (perlové svetlo) vľavo hore – sústredné kruhy s malým krytím, celé vnútri karty
    let (cx, cy) = (p.x + p.w * 0.24, p.y + p.h * 0.30);
    let rmax = (p.h * 0.28).min(p.w * 0.2);
    for i in 0..8 {
        let (rr, a) = (rmax * (1.0 - i as f32 * 0.1), 5.0);
        k.obdlznik_a(cx - rr, cy - rr, 2.0 * rr, 2.0 * rr, rr, if t.tmava { 0x6F9BDA } else { 0xFFFFFF }, a);
    }
    k.lem_svetla(
        p.x,
        p.y,
        p.w,
        p.h,
        r,
        1.5,
        if t.tmava { 0xEAF2FF } else { 0xFFFFFF },
        if t.tmava { 110 } else { 200 },
    );
}

/// **H383:** rozloženie panela Počasie (body) – podľa neho kreslenie aj skúšky (nič sa neprekrýva, všetko vo vnútri
/// panela).
#[derive(Debug, Clone, PartialEq)]
pub struct RozlozeniePocasia {
    /// vnútro panela (bez okrajov)
    pub vnutro: Obdlznik,
    /// riadok hore: obec vľavo a vpravo východ a západ slnka (ak sa zmestia)
    pub hlavicka: Obdlznik,
    pub obec: Obdlznik,
    pub slnko: Option<Obdlznik>,
    /// dnes: veľká ikona, teplota a vedľa nej stĺpec (popis, pocitová, vietor a zrážky)
    pub ikona_dnes: Obdlznik,
    /// vietor a zrážky vo vlastnom (treťom) riadku stĺpca; inak za pocitovou teplotou, ak sa zmestia
    pub treti_riadok: bool,
    pub teplota: Obdlznik,
    pub text_dnes: Obdlznik,
    /// zvislá poloha deliacej čiary
    pub ciara_y: f32,
    /// dni: stĺpec, ikona a obdĺžnik teplôt (pri 3 dňoch vedľa ikony, inak pod ňou); H412: pri nedostatku miesta
    /// úsporne vedľa ikony v jednom riadku, prípadne menej dní, ako sa žiadalo
    pub dni: Vec<(Obdlznik, Obdlznik, Obdlznik)>,
    /// teploty dňa v dvoch riadkoch (najvyššia nad najnižšou)
    pub teploty_pod_sebou: bool,
    /// **H410:** názov dňa vľavo od ikony v tom istom riadku (`dni[i].0` je miesto názvu) – nízky panel Počasie
    pub dni_v_riadku: bool,
    /// riadok zdroja (licencia CC BY 4.0)
    pub zdroj: Obdlznik,
}

/// Výška riadku rezu (od vrchu diakritiky po spodok dolných dĺžňov).
fn vyska_riadku(r: Rez) -> f32 {
    (HORE - DOLE) * r.velkost
}

/// **H383:** rez teploty dnes – tenké číslice hodín ([`rez_hodin`]) s výškou 1,55 × nadpis.
pub fn rez_teploty_dnes(st: &StupnicaTv) -> Rez {
    let h = rez_hodin(st, 1.0);
    let velkost = (st.nadpis.velkost * 1.55).round();
    Rez { meno: h.meno, velkost, hrubka: h.hrubka * velkost / h.velkost.max(1.0) }
}

/// Šírka teplôt dňa „max°  min°“ v jednom riadku.
fn sirka_teplot(k: &Kreslic, d: &crate::udalosti::DenPredpovede, rez: Rez) -> f32 {
    k.sirka_cisel(&texty::stupne(d.max_c), rez)
        + rez.velkost * 0.6
        + k.sirka_cisel(&texty::stupne(d.min_c), rez)
}

/// Veľkosť malých ikon v riadkoch (východ a západ slnka, vietor, zrážky) pri reze `r`.
fn mala_ikona(r: Rez) -> f32 {
    (r.velkost * 1.5).round()
}

/// **H383:** rozloženie panela Počasie `po` pre `dni` dní predpovede (3, 5, 7 – najviac koľko poslala služba).
///
/// **H412 (meranie H409: orezanie televízora 36 × 16 a mierka od 1,16 – teploty dní pod okrajom panela a cez riadok
/// zdroja):** keď sa rozloženie H383 nezmestí ani po najmenšie ikony, skúsi sa úspornejšie – menšia medzera pod
/// dneškom a pri najviac 3 dňoch teploty vedľa ikony v jednom riadku („5°  −2°“); ak ani to nestačí, ukáže sa menej
/// dní (prvé dni predpovede). Text ostáva rezom popisu (nie menší), panel sa nemení.
pub fn rozlozenie_pocasia(
    k: &Kreslic,
    st: &StupnicaTv,
    p: &crate::udalosti::Pocasie,
    po: Obdlznik,
    dni: usize,
) -> RozlozeniePocasia {
    let n = dni.min(p.predpoved.len());
    let (ro, zmesti) = rozlozenie_pocasia_pre(k, st, p, po, n, false);
    if zmesti {
        return ro;
    }
    let mut posledne = ro;
    for m in (1..=n).rev() {
        let (ro, zmesti) = rozlozenie_pocasia_pre(k, st, p, po, m, true);
        if zmesti {
            return ro;
        }
        posledne = ro;
    }
    posledne
}

/// Rozloženie pre presne `n` dní; `usporne` = úspornejší variant H412. Vráti aj to, či sa všetko zmestilo nad
/// riadok zdroja.
fn rozlozenie_pocasia_pre(
    k: &Kreslic,
    st: &StupnicaTv,
    p: &crate::udalosti::Pocasie,
    po: Obdlznik,
    n: usize,
    usporne: bool,
) -> (RozlozeniePocasia, bool) {
    let (rp, rt, rz) = (st.popis, st.text, st.rok_karty());
    let rtd = rez_teploty_dnes(st);
    let pad = 28.0;
    let vnutro = Obdlznik::novy(po.x + pad, po.y + 18.0, po.w - 2.0 * pad, po.h - 18.0 - 12.0);
    let (x0, w) = (vnutro.x, vnutro.w);
    // hlavička: obec a východ / západ slnka
    let hlavicka = Obdlznik::novy(x0, vnutro.y, w, vyska_riadku(rp).max(mala_ikona(rp)));
    let ik_m = mala_ikona(rp);
    let slnko = match (&p.vychod, &p.zapad) {
        (Some(v), Some(z)) => {
            let sw = 2.0 * (ik_m + 4.0) + k.sirka_cisel(v, rp) + k.sirka_cisel(z, rp) + 20.0;
            (sw <= w * 0.55).then(|| Obdlznik::novy(x0 + w - sw, hlavicka.y, sw, hlavicka.h))
        }
        _ => None,
    };
    let obec = Obdlznik::novy(x0, hlavicka.y, slnko.map_or(w, |s| s.x - 16.0 - x0), hlavicka.h);
    // zdroj dole
    let zdroj = Obdlznik::novy(x0, vnutro.y + vnutro.h - vyska_riadku(rz), w, vyska_riadku(rz));
    // dni: šírka stĺpca
    let cw = if n > 0 { w / n as f32 } else { w };
    let jeden_riadok = n > 0 && p.predpoved.iter().take(n).all(|d| sirka_teplot(k, d, rp) <= cw - 12.0);
    // pri 3 dňoch (široký stĺpec) teploty vedľa ikony, pod sebou; H410: pri nízkom paneli (Dnes s troma riadkami)
    // vedľa ikony v jednom riadku („4° 1°“) – ikony dní nemusia byť drobné
    let vedla = n > 0 && n <= 3;
    let sirka_jedna = p.predpoved.iter().take(n).map(|d| sirka_teplot(k, d, rp)).fold(0.0f32, f32::max);
    // H412: úsporne hneď vedľa ikony v jednom riadku, ak popri ňom ostane ikona aspoň 36 bodov (H410 to inak skúsi
    // až pri zmenšovaní)
    let mut vedla_jeden = usporne && vedla && cw - sirka_jedna - 24.0 >= 36.0;
    // H410: ešte nižší panel – názov dňa vľavo od ikony v tom istom riadku (najširší názov zo všetkých jazykov)
    let mut v_riadku = false;
    let sirka_dna = p
        .predpoved
        .iter()
        .take(n)
        .flat_map(|d| Jazyk::VSETKY.iter().map(move |j| texty::den_kratko(*j, d.den_v_tyzdni)))
        .map(|t| k.sirka(t, rp))
        .fold(0.0f32, f32::max);
    let max_teplot = p
        .predpoved
        .iter()
        .take(n)
        .map(|d| k.sirka_cisel(&texty::stupne(d.max_c), rp).max(k.sirka_cisel(&texty::stupne(d.min_c), rp)))
        .fold(0.0f32, f32::max);
    let s_den_pref: f32 = match n {
        0..=3 => 104.0,
        4..=5 => 80.0,
        _ => 64.0,
    };
    // dnes: ikona | teplota | stĺpec (popis, pocitová, vietor a zrážky)
    let h_stlpca = |treti: bool| vyska_riadku(rt) + if treti { 2.0 } else { 1.0 } * (vyska_riadku(rp) + 2.0);
    let mut treti_riadok = true;
    // H410: v najnižšom paneli (veľké písmo, Dnes so štyrmi riadkami) bez riadku obce a slnka – dnes hneď hore;
    // H453: bez mena obce aj bez východu a západu slnka riadok nie je vôbec
    let mut bez_hlavicky = p.obec.trim().is_empty() && slnko.is_none();
    let y_hore = |bez: bool| if bez { vnutro.y } else { hlavicka.y + hlavicka.h + 4.0 };
    // výška dní pri ikone s
    let nazov = vyska_riadku(rp) + 4.0;
    let teploty_pod_sebou = |vedla_jeden: bool| (vedla && !vedla_jeden) || (!vedla && !jeden_riadok);
    let vyska_dni = |s: f32, vedla_jeden: bool, v_riadku: bool| {
        if vedla && v_riadku {
            s.max(vyska_riadku(rp))
        } else if vedla && vedla_jeden {
            nazov + s.max(vyska_riadku(rp))
        } else if vedla {
            nazov + s.max(2.0 * vyska_riadku(rp))
        } else if teploty_pod_sebou(false) {
            nazov + s + 4.0 + 2.0 * vyska_riadku(rp)
        } else {
            nazov + s + 4.0 + vyska_riadku(rp)
        }
    };
    let dole = zdroj.y - 6.0;
    let medzera = if usporne { 14.0 } else { 22.0 };
    let s_max_sirka = if vedla_jeden {
        cw - sirka_jedna - 24.0
    } else if vedla {
        cw - max_teplot - 24.0
    } else {
        cw - 12.0
    };
    let mut s_den = s_den_pref.min(s_max_sirka).max(28.0);
    let mut s_dnes = 128.0f32;
    let h_dnes = |s: f32, treti: bool| s.max(h_stlpca(treti)).max(rtd.velkost * 1.3);
    // zmenšovanie, kým sa nezmestí: najprv ikona dnes (do 104), potom vietor a zrážky za pocitovú teplotu, potom
    // dni (do 52), H410: pri 3 dňoch teploty vedľa ikony v jednom riadku, potom dni (do 36), potom dnes (do 72)
    while y_hore(bez_hlavicky)
        + h_dnes(s_dnes, treti_riadok)
        + medzera
        + vyska_dni(s_den, vedla_jeden, v_riadku)
        > dole
    {
        // H410: menšia ikona dňa má zmysel, len keď zníži riadok dní (pri teplotách pod sebou vedľa ikony je riadok
        // vysoký ako dve teploty – ikona do tej výšky ho nezvyšuje)
        let pomaha = vyska_dni(s_den - 2.0, vedla_jeden, v_riadku) < vyska_dni(s_den, vedla_jeden, v_riadku);
        if s_dnes > 104.0 {
            s_dnes -= 4.0;
        } else if treti_riadok {
            treti_riadok = false;
        } else if s_den > 52.0 && pomaha {
            // H410: najmenej na hranicu stupňa (šírka stĺpca nemusí byť násobok 2 – 36,4 → 34,4)
            s_den = (s_den - 2.0).max(52.0);
        } else if vedla && !vedla_jeden && cw - sirka_jedna - 24.0 >= 36.0 {
            // len keď sa ikona aspoň 36 bodov s teplotami v jednom riadku zmestí do stĺpca
            vedla_jeden = true;
            s_den = s_den.min(cw - sirka_jedna - 24.0);
        } else if s_den > 36.0 && pomaha {
            s_den = (s_den - 2.0).max(36.0);
        } else if s_dnes > 72.0 {
            s_dnes -= 4.0;
        } else if vedla && !v_riadku && cw - 20.0 - sirka_dna - 16.0 - sirka_jedna >= 36.0 {
            // medzi skupinami dní aspoň 20 bodov, vnútri 6 (názov – ikona) a 10 (ikona – teploty); H439: ikona aj tu
            // aspoň 36 bodov (H412) – inak radšej úsporný variant a menej dní
            v_riadku = true;
            s_den = s_den.min(cw - 20.0 - sirka_dna - 16.0 - sirka_jedna);
        } else if !bez_hlavicky {
            bez_hlavicky = true;
        } else if usporne && n == 1 && !v_riadku && cw - 20.0 - sirka_dna - 10.0 - sirka_jedna >= 0.0 {
            // posledná možnosť (H439: až po úspornom variante H412 s jediným dňom): názov dňa a teploty bez ikony
            v_riadku = true;
            s_den = 0.0;
        } else {
            break;
        }
    }
    let y_dnes = y_hore(bez_hlavicky);
    // H412: či sa všetko zmestilo nad riadok zdroja (inak úsporne, prípadne menej dní)
    let zmesti = y_dnes + h_dnes(s_dnes, treti_riadok) + medzera + vyska_dni(s_den, vedla_jeden, v_riadku)
        <= dole + 0.01;
    let (hlavicka, obec, slnko) = if bez_hlavicky {
        let h = Obdlznik::novy(x0, vnutro.y, w, 0.0);
        (h, Obdlznik::novy(x0, vnutro.y, 0.0, 0.0), None)
    } else {
        (hlavicka, obec, slnko)
    };
    let hd = h_dnes(s_dnes, treti_riadok);
    let ikona_dnes = Obdlznik::novy(x0 - 8.0, y_dnes + (hd - s_dnes) / 2.0, s_dnes, s_dnes);
    let tx = ikona_dnes.x + s_dnes + 14.0;
    let tw = k.sirka_cisel(&texty::teplota(p.teplota_c), rtd);
    let teplota = Obdlznik::novy(tx, y_dnes + (hd - rtd.velkost * 1.3) / 2.0, tw, rtd.velkost * 1.3);
    let sx = tx + tw + 20.0;
    let hs = h_stlpca(treti_riadok);
    let text_dnes = Obdlznik::novy(sx, y_dnes + (hd - hs) / 2.0, (x0 + w - sx).max(0.0), hs);
    let ciara_y = y_dnes + hd + medzera / 2.0;
    let y_dni = ciara_y + medzera / 2.0;
    let vd = vyska_dni(s_den, vedla_jeden, v_riadku);
    let teploty_pod_sebou = teploty_pod_sebou(vedla_jeden);
    let dni_v: Vec<(Obdlznik, Obdlznik, Obdlznik)> = (0..n)
        .map(|i| {
            let stlpec = Obdlznik::novy(x0 + i as f32 * cw, y_dni, cw, vd);
            let y_ik = y_dni + nazov;
            if vedla && v_riadku {
                // H410: názov dňa, ikona a teploty v jednom riadku – spolu na stred stĺpca (názov kreslenie podľa
                // `RozlozeniePocasia::dni_v_riadku` vľavo od ikony); bez ikony (`s_den` 0) len názov a teploty
                let medzi = if s_den > 0.0 { 6.0 + s_den + 10.0 } else { 10.0 };
                let sw = sirka_dna + medzi + sirka_jedna;
                let x0 = stlpec.x + (cw - sw) / 2.0;
                let xi = x0 + sirka_dna + 6.0;
                let ik = Obdlznik::novy(xi, y_dni + (vd - s_den) / 2.0, s_den, s_den);
                let h1 = vyska_riadku(rp);
                let tep = Obdlznik::novy(x0 + sirka_dna + medzi, y_dni + (vd - h1) / 2.0, sirka_jedna, h1);
                (Obdlznik::novy(x0, y_dni, sirka_dna, vd), ik, tep)
            } else if vedla && vedla_jeden {
                // H410, H412: ikona a vedľa nej „max°  min°“ v jednom riadku – spolu na stred stĺpca, zvisle na stred
                let sw = s_den + 12.0 + sirka_jedna;
                let xi = stlpec.x + (cw - sw) / 2.0;
                let (h1, hr) = (s_den.max(vyska_riadku(rp)), vyska_riadku(rp));
                let ik = Obdlznik::novy(xi, y_ik + (h1 - s_den) / 2.0, s_den, s_den);
                let tep = Obdlznik::novy(xi + s_den + 12.0, y_ik + (h1 - hr) / 2.0, sirka_jedna, hr);
                (stlpec, ik, tep)
            } else if vedla {
                // ikona a vedľa nej teploty pod sebou – spolu na stred stĺpca
                let sw = s_den + 12.0 + max_teplot;
                let xi = stlpec.x + (cw - sw) / 2.0;
                let ik = Obdlznik::novy(xi, y_ik, s_den, s_den);
                let h2 = 2.0 * vyska_riadku(rp);
                let tep =
                    Obdlznik::novy(xi + s_den + 12.0, y_ik + (s_den - h2).max(0.0) / 2.0, max_teplot, h2);
                (stlpec, ik, tep)
            } else {
                let ik = Obdlznik::novy(stlpec.x + (cw - s_den) / 2.0, y_ik, s_den, s_den);
                let riadkov = if teploty_pod_sebou { 2.0 } else { 1.0 };
                let tep =
                    Obdlznik::novy(stlpec.x + 4.0, y_ik + s_den + 4.0, cw - 8.0, riadkov * vyska_riadku(rp));
                (stlpec, ik, tep)
            }
        })
        .collect();
    let ro = RozlozeniePocasia {
        vnutro,
        hlavicka,
        obec,
        slnko,
        ikona_dnes,
        treti_riadok,
        teplota,
        text_dnes,
        ciara_y,
        dni: dni_v,
        dni_v_riadku: vedla && v_riadku,
        teploty_pod_sebou,
        zdroj,
    };
    (ro, zmesti)
}

/// **H383 (vlastník 23. 12. 2026):** panel Počasie v štýle ORCHIDEA – karta hlbokej modrej (podklad
/// [`karta_pocasia`]), hore obec (mätovo) a východ a západ slnka; **dnes veľko** (ikona z 29 druhov podľa kódu WMO
/// a dňa či noci, teplota tenkými číslicami hodín, popis, pocitová teplota, vietor, zrážky); pod tenkou čiarou
/// **3, 5 alebo 7 dní** (Nastavenia → Počasie na Domove) – pri 3 dňoch veľké ikony a teploty vedľa nich, pri 5 a 7
/// menšie. Riadok zdroja Open-Meteo najmenším rezom (licencia CC BY 4.0). Rozloženie [`rozlozenie_pocasia`].
/// **H453:** `z` – blok je zameraný; bez zadanej obce bez ikony a riadok s výzvou len pri zameraní ([`bez_obce`]).
#[allow(clippy::too_many_arguments)]
fn pocasie(
    k: &mut Kreslic,
    t: &Tema,
    st: &StupnicaTv,
    j: Jazyk,
    (pd, z): (&PocasieDomova, bool),
    po: Obdlznik,
    dni: usize,
) {
    use orchidea_vzhlad::ikony_pocasia::IkonaPocasia as I;
    let fk = farby_karty_pocasia(t);
    let (rp, rt) = (st.popis, st.text);
    let Some(p) = pd.udaje() else {
        let s = 104.0;
        let tx = if bez_obce(pd) {
            po.x + 28.0
        } else {
            crate::ikony_pocasia::kresli(k, t, I::Zamracene, po.x + 28.0, po.y + 24.0, s);
            po.x + 28.0 + s + 20.0
        };
        let z1 = po.y + 34.0 + HORE * st.nadpis.velkost;
        k.text(texty::text(j, "pocasie.nadpis"), tx, z1, st.nadpis, fk.text);
        let z2 = z1 - DOLE * st.nadpis.velkost + 10.0 + HORE * rp.velkost;
        if let Some(s) = popis_bez_udajov(k, j, (pd, z), po.x + po.w - 28.0 - tx, rp) {
            k.text(&s, tx, z2, rp, fk.text_druhy);
        }
        return;
    };
    let ro = rozlozenie_pocasia(k, st, p, po, dni);
    let v_strede = |o: Obdlznik, r: Rez| zakladna_v_strede(o.y, o.h, r);
    let ikm = mala_ikona(rp);
    // hlavička: obec mätovo, vpravo východ a západ slnka
    // H410: v najnižšom paneli bez riadku obce (šírka 0); H453: ani bez mena obce
    if ro.obec.w > 0.0 && !p.obec.trim().is_empty() {
        let obec = crate::s3::detail::skrat(k, &p.obec, ro.obec.w, rp);
        k.text(&obec, ro.obec.x, v_strede(ro.hlavicka, rp), rp, fk.akcent);
    }
    if let (Some(s), Some(v), Some(z)) = (ro.slnko, &p.vychod, &p.zapad) {
        let yi = s.y + (s.h - ikm) / 2.0;
        let mut x = s.x;
        for (i, c) in [(I::VychodSlnka, v), (I::ZapadSlnka, z)] {
            crate::ikony_pocasia::kresli(k, t, i, x, yi, ikm);
            x = k.cisla(c, x + ikm + 4.0, v_strede(s, rp), rp, fk.text_druhy) + 20.0;
        }
    }
    // dnes: ikona a teplota
    let ik = crate::ikony_pocasia::ikona(p.kod, p.stav, p.je_den);
    let o = ro.ikona_dnes;
    crate::ikony_pocasia::kresli(k, t, ik, o.x, o.y, o.w);
    let rtd = rez_teploty_dnes(st);
    let te = ro.teplota;
    k.cisla(
        &texty::teplota(p.teplota_c),
        te.x,
        v_strede(te, rtd),
        rtd,
        prvky_tv::farba_teploty(t, p.teplota_c, fk.plocha),
    );
    // stĺpec vedľa teploty: popis, pocitová, vietor a zrážky (čo sa nezmestí, vypadne)
    let td = ro.text_dnes;
    let popis = match texty::popis_ikony(j, ik) {
        "" => texty::stav_pocasia(j, p.stav),
        s => s,
    };
    let z1 = td.y + HORE * rt.velkost;
    let popis = crate::s3::detail::skrat(k, popis, td.w, rt);
    k.text(&popis, td.x, z1, rt, fk.text);
    let z2 = z1 - DOLE * rt.velkost + 2.0 + HORE * rp.velkost;
    let mut x = td.x;
    if let Some(pc) = p.pocitova_c {
        let s = texty::text_s(j, "pocasie.pocitovo", &[("t", &texty::teplota(pc))]);
        if k.sirka(&s, rp) <= td.w {
            x = k.text(&s, td.x, z2, rp, fk.text_druhy) + 18.0;
        }
    }
    // vietor a zrážky: vlastný riadok, alebo za pocitovou teplotou (keď na tretí nie je miesto)
    let z3 = if ro.treti_riadok {
        x = td.x;
        z2 - DOLE * rp.velkost + 2.0 + HORE * rp.velkost
    } else {
        z2
    };
    let yi = z3 - rp.velkost * 0.55 - ikm / 2.0;
    let mut casti: Vec<(I, String)> = Vec::new();
    if let Some(v) = p.vietor_kmh {
        casti.push((I::Vietor, format!("{v} km/h")));
    }
    if let Some(mm) = p.zrazky_mm {
        let mm =
            texty::text_s(j, "pocasie.zrazky", &[("mm", &orchidea_lokalizacia::cislo(f64::from(mm), 1, j))]);
        casti.push((I::Zrazky, mm));
    }
    let zaciatok = x;
    for (i, (ic, s)) in casti.iter().enumerate() {
        let medzera = if i == 0 || x == zaciatok { 0.0 } else { 18.0 };
        if x + medzera + ikm + 2.0 + k.sirka(s, rp) > td.x + td.w {
            break;
        }
        x += medzera;
        crate::ikony_pocasia::kresli(k, t, *ic, x - 4.0, yi, ikm);
        x = k.text(s, x + ikm - 2.0, z3, rp, fk.text_druhy);
    }
    // tenká deliaca čiara – mätová, slabnúca do strán
    let (xc0, wc) = (ro.vnutro.x, ro.vnutro.w);
    for (od, do_, a) in
        [(0.0, 0.12, 25.0), (0.12, 0.3, 50.0), (0.3, 0.7, 80.0), (0.7, 0.88, 50.0), (0.88, 1.0, 25.0)]
    {
        k.obdlznik_a(xc0 + wc * od, ro.ciara_y - 1.0, wc * (do_ - od), 2.0, 0.0, fk.akcent, a);
    }
    // dni
    for ((stlpec, ik_o, tep), d) in ro.dni.iter().zip(&p.predpoved) {
        let den = texty::den_kratko(j, d.den_v_tyzdni);
        if ro.dni_v_riadku {
            // H410: názov vľavo od ikony, zarovnaný vpravo k ikone, na strede riadku teplôt
            let z = tep.y + HORE * rp.velkost;
            k.text(den, stlpec.x + stlpec.w - k.sirka(den, rp), z, rp, fk.text_druhy);
        } else {
            k.text_v_strede(den, stlpec.x, stlpec.w, stlpec.y + HORE * rp.velkost, rp, fk.text_druhy);
        }
        let ic = crate::ikony_pocasia::ikona(d.kod, d.stav, Some(true));
        if ik_o.w > 0.0 {
            crate::ikony_pocasia::kresli(k, t, ic, ik_o.x, ik_o.y, ik_o.w);
        }
        let (tmax, tmin) = (texty::stupne(d.max_c), texty::stupne(d.min_c));
        let fmax = prvky_tv::farba_teploty(t, d.max_c, fk.plocha);
        if ro.teploty_pod_sebou {
            // pri teplotách vedľa ikony zarovnané vľavo, pod ikonou na stred
            let vedla = tep.y < ik_o.y + ik_o.h;
            let z_max = tep.y + HORE * rp.velkost;
            let z_min = z_max - DOLE * rp.velkost + HORE * rp.velkost;
            if vedla {
                k.cisla(&tmax, tep.x, z_max, rp, fmax);
                k.cisla(&tmin, tep.x, z_min, rp, fk.text_druhy);
            } else {
                let c = |k: &Kreslic, s: &str| tep.x + (tep.w - k.sirka_cisel(s, rp)) / 2.0;
                let (xa, xb) = (c(k, &tmax), c(k, &tmin));
                k.cisla(&tmax, xa, z_max, rp, fmax);
                k.cisla(&tmin, xb, z_min, rp, fk.text_druhy);
            }
        } else {
            let sw = sirka_teplot(k, d, rp);
            // H412: vedľa ikony zarovnané vľavo, pod ikonou na stred
            let xa = if tep.x >= ik_o.x + ik_o.w - 0.01 { tep.x } else { tep.x + (tep.w - sw) / 2.0 };
            let x2 = k.cisla(&tmax, xa, tep.y + HORE * rp.velkost, rp, fmax) + rp.velkost * 0.6;
            k.cisla(&tmin, x2, tep.y + HORE * rp.velkost, rp, fk.text_druhy);
        }
    }
    // zdroj údajov (CC BY 4.0)
    let rz = st.rok_karty();
    k.text(
        texty::text(j, "pocasie.zdroj_kratko"),
        ro.zdroj.x,
        ro.zdroj.y + HORE * rz.velkost,
        rz,
        fk.text_druhy,
    );
}

/// Čas „20:45“ (24-hodinový vo všetkých jazykoch).
fn cas(c: Cas) -> String {
    orchidea_lokalizacia::datum::cas(c.hodina, c.minuta)
}

/// Prvé spustenie Počasia: Domov bez počasia pod tmavou clonou a okno [`OknoPocasia`] – text o súkromí a výber
/// kraj → obec z miestneho zoznamu (pri výbere sa nič neposiela). Rozmery okna podľa stupnice TV, najviac bezpečná
/// plocha; pri väčšom písme v dvoch krokoch (najprv text, potom zoznamy).
pub fn prve_spustenie_pocasia(d: &Domov, v: &Vzhlad, mierka: f32, okno: &OknoPocasia) -> Kreslic {
    let k = podklad_pocasia(d, v, mierka);
    pocasie_na_podklade(k, d, v, okno)
}

/// Rozmery okna Počasia (body): x, y, šírka, výška.
fn okno_pocasia(st: &StupnicaTv) -> (f32, f32, f32, f32) {
    let r = |b: f32| st.rozmer(b);
    let (w, h) = (r(1120.0).min(W - 2.0 * st.okraj_x()), r(900.0).min(H - 2.0 * st.okraj_y()));
    ((W - w) / 2.0, (H - h) / 2.0, w, h)
}

/// H57 (A, 7. 12. 2026): obdĺžnik okna Počasia (body) – [`pocasie_na_podklade`] kreslí len vnútri neho, hostiteľ
/// tak pri klávese v okne obnoví z podkladu a prenesie na obrazovku len tento obdĺžnik (nie celú obrazovku).
pub fn oblast_okna_pocasia(d: &Domov) -> Obdlznik {
    let (x, y, w, h) = okno_pocasia(d.stupnica());
    Obdlznik::novy(x, y, w, h)
}

/// H27: podklad okna Počasia – Domov bez počasia pod tmavou clonou, tieň a plocha okna; od stavu okna nezávisí.
/// Hostiteľ si ho môže uložiť a pri klávese v okne kresliť len [`pocasie_na_podklade`] (na RPi 400 bolo celé
/// okno pri každom klávese ~3 s). `prve_spustenie_pocasia` = toto + `pocasie_na_podklade`, bod po bode.
///
/// Podklad okna Počasia má **jednu cestu**: Domov z [`bez_pocasia`] (farebné pozadie) → [`podklad_pocasia_na`].
/// Tu sa Domov bez počasia kreslí celý; [`podklad_pocasia_z`] ho zloží z podkladu H36, KLÍČ zo svojej pamäte.
pub fn podklad_pocasia(d: &Domov, v: &Vzhlad, mierka: f32) -> Kreslic {
    let t = v.tema;
    let mut k = Kreslic::novy(W, H, mierka, t.okolie);
    prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, d.stupnica().okraje);
    kresli_obsah(&mut k, &bez_pocasia(d), v);
    podklad_pocasia_na(k, d, v)
}

/// H57 (A 7483156962 bod 5): podklad okna Počasia z podkladu Domova hostiteľa (H36) – Domov bez počasia sa
/// **zloží z uložených kusov** (nakreslí sa len kus počasia, prípadne kusy, ktoré v pamäti ešte nie sú), nie celý
/// znova; potom [`podklad_pocasia_na`]. Bod po bode rovnaké ako [`podklad_pocasia`] v mierke podkladu `p`.
/// Okno má vždy farebné pozadie – pri pozadí 2 (atmosféra) sa preto kreslí ako [`podklad_pocasia`].
pub fn podklad_pocasia_z(p: &mut Podklad, d: &Domov, v: &Vzhlad) -> Kreslic {
    let mierka = p.kluc.mierka;
    if v.pozadie != PozadieDomova::Farebne {
        return podklad_pocasia(d, v, mierka);
    }
    let (_, vyrez) = oblast(&bez_pocasia(d), v, p, Obdlznik::novy(0.0, 0.0, W, H));
    let mut k = Kreslic::novy(W, H, mierka, v.tema.okolie);
    if (vyrez.sirka, vyrez.vyska) != (k.p.sirka, k.p.vyska) {
        return podklad_pocasia(d, v, mierka);
    }
    k.p.body = vyrez.body;
    podklad_pocasia_na(k, d, v)
}

/// H62 (A, 7. 12. 2026): Domov bez počasia – obsah pod clonou okna Počasia ([`podklad_pocasia`]).
pub fn bez_pocasia(d: &Domov) -> Domov {
    let mut bez = d.clone();
    bez.zrus_pocasie();
    bez
}

/// H62 (A, 7. 12. 2026): podklad okna Počasia na **hotovom obraze** Domova bez počasia `k` (plátno celej obrazovky
/// z [`bez_pocasia`] s pozadím Farebne) – tmavá clona, tieň a plocha okna; bod po bode ako [`podklad_pocasia`].
/// Spoločný posledný krok všetkých podkladov okna Počasia (pozri [`podklad_pocasia`]).
pub fn podklad_pocasia_na(mut k: Kreslic, d: &Domov, v: &Vzhlad) -> Kreslic {
    let t = v.tema;
    k.clona(0.0, 0.0, W, H, CLONA_OBRAZU, 200);
    // Domov pod tmavou clonou nie je na čítanie – meria sa len okno
    if let Some(m) = k.merania.as_mut() {
        m.clear();
    }
    let (x, y, w, h) = okno_pocasia(d.stupnica());
    k.tien(x, y, w, h, R_VELKE, 32.0, t.tien.max(6));
    k.obdlznik(x, y, w, h, R_VELKE, t.plocha_vyssia);
    k
}

/// H27: obsah okna Počasia (symbol, nadpis, text o súkromí, zoznamy, tlačidlá) na podklade z [`podklad_pocasia`].
pub fn pocasie_na_podklade(podklad: Kreslic, d: &Domov, v: &Vzhlad, okno: &OknoPocasia) -> Kreslic {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let r = |b: f32| st.rozmer(b);
    let mut k = podklad;
    let (x, y, w, h) = okno_pocasia(st);
    let p = r(56.0);
    // H238: farebný symbol ako na Domove
    prvky_tv::pocasie_farebne(&mut k, t, StavPocasia::Polojasno, x + p - r(8.0), y + r(28.0), r(88.0));
    let nadpis_y = y + r(72.0) + st.nadpis.velkost / 2.0;
    k.text(texty::text(j, "pocasie.nadpis"), x + r(160.0), nadpis_y, st.nadpis, t.text);
    let mut ty = y + r(176.0);
    if okno.krok_sukromie() || !okno.dva_kroky() {
        for riadok in
            prvky_tv::zalom(&k, texty::text(j, "pocasie.prve_spustenie.sukromie"), w - 2.0 * p, st.popis)
        {
            k.text(&riadok, x + p, ty, st.popis, t.text);
            ty += st.popis.velkost + r(18.0);
        }
    }
    let zdroj_y = y + h - p - r(72.0) - r(24.0);
    if okno.zoznamy() {
        kresli_zoznamy(
            &mut k,
            t,
            st,
            j,
            okno,
            x + p,
            w - 2.0 * p,
            ty + r(12.0),
            zdroj_y - r(24.0) - st.popis.velkost,
        );
    }
    // zdroj údajov pri zoznamoch (v prvom kroku je Open-Meteo menované v texte – pri väčšom písme by sa nezmestil)
    if okno.zoznamy() {
        k.text(texty::text(j, "pocasie.zdroj"), x + p, zdroj_y, st.popis, t.text_druhy);
    }
    // tlačidlá – zamerané má akcent a rámik, inak neutrálne
    let (by, bh) = (y + h - p - r(72.0), r(72.0));
    let mut bx = x + p;
    for (tx, z) in [
        ("pocasie.prve_spustenie.zadat_miesto", ZameranieOkna::ZadatMiesto),
        ("pocasie.prve_spustenie.bez_pocasia", ZameranieOkna::BezPocasia),
    ] {
        let s = texty::text(j, tx);
        let bw = k.sirka(s, st.text) + r(80.0);
        let zamerane = okno.zameranie() == z;
        k.obdlznik(bx, by, bw, bh, R_VELKE, if zamerane { t.akcent } else { t.prvok_pod_mysou });
        let f = if zamerane { t.akcent_text } else { t.text };
        k.text(s, bx + r(40.0), zakladna_v_strede(by, bh, st.text), st.text, f);
        if zamerane {
            zameranie(&mut k, t, bx, by, bw, bh, R_VELKE);
        }
        bx += bw + r(32.0);
    }
    k
}

/// Zoznamy kraj a obec od `hore` po `dole` (základná čiara nadpisov stĺpcov je `hore`).
#[allow(clippy::too_many_arguments)]
fn kresli_zoznamy(
    k: &mut Kreslic,
    t: &Tema,
    st: &StupnicaTv,
    j: Jazyk,
    okno: &OknoPocasia,
    x: f32,
    w: f32,
    hore: f32,
    dole: f32,
) {
    let r = |b: f32| st.rozmer(b);
    let (lw, medzera) = (r(440.0).min(w * 0.45), r(32.0));
    let (ox, ow) = (x + lw + medzera, w - lw - medzera);
    k.text(texty::text(j, "pocasie.prve_spustenie.kraj"), x, hore, st.popis, t.text_druhy);
    k.text(texty::text(j, "pocasie.prve_spustenie.obec"), ox, hore, st.popis, t.text_druhy);
    let rh = r(52.0).max(st.popis.velkost + r(24.0));
    let zaciatok = hore + r(20.0);
    let riadkov = (((dole - zaciatok) / rh).floor() as usize).max(1);
    // H41: o toľko riadkov posunie CH± (Page Up / Page Down)
    okno.zapis_stranu(riadkov);
    let (kraj, obec) = okno.vyber();
    let z = okno.zameranie();
    let stlpec = |k: &mut Kreslic, polozky: &[String], vybrana: usize, zamerany: bool, sx: f32, sw: f32| {
        let prvy = prvy_viditelny(vybrana, polozky.len(), riadkov);
        for (i, text) in polozky.iter().enumerate().skip(prvy).take(riadkov) {
            let ry = zaciatok + (i - prvy) as f32 * rh;
            let (vh, je_vybrana) = (rh - r(8.0), i == vybrana);
            if je_vybrana {
                k.obdlznik(sx, ry, sw, vh, R, if zamerany { t.akcent } else { t.prvok_pod_mysou });
            }
            let f = if je_vybrana && zamerany { t.akcent_text } else { t.text };
            k.text(text, sx + r(20.0), zakladna_v_strede(ry, vh, st.popis), st.popis, f);
            if je_vybrana && zamerany {
                zameranie(k, t, sx, ry, sw, vh, R);
            }
        }
    };
    let mena: Vec<String> = okno.kraje().iter().map(|k| k.kraj.clone()).collect();
    stlpec(k, &mena, kraj, z == ZameranieOkna::Kraje, x, lw);
    if let Some(kr) = okno.kraje().get(kraj) {
        stlpec(k, &kr.obce, obec, z == ZameranieOkna::Obce, ox, ow);
    }
}

/// Posun šetriča proti vypáleniu OLED: 9 polôh v mriežke ±8 bodov, mení sa každú minútu.
pub fn posun_setrica(c: Cas) -> (f32, f32) {
    let i = (c.hodina as u32 * 60 + c.minuta as u32) % 9;
    ((i % 3) as f32 * 8.0 - 8.0, (i / 3) as f32 * 8.0 - 8.0)
}

/// Šetrič obrazovky „Nočná orchidea“ – čierna plocha (OLED nesvieti), veľký tlmený kvet, hodiny, dátum a meniny.
/// Prekreslí sa raz za minútu s posunom [`posun_setrica`]; po 30 min TV do pohotovosti cez CEC (KLÍČ).
pub fn setric(d: &Domov, v: &Vzhlad, mierka: f32) -> Kreslic {
    setric_s_casom(d, v, mierka, true)
}

/// **H164 (A, kontrola šetriča):** šetrič „Nočná orchidea“ ako [`setric`]; `cas_znamy` = hostiteľ má čas zo siete
/// (SNTP). Bez neho len tlmený kvet s posunom – hodiny, dátum a meniny nie (krabička bez hodín s batériou by pred SNTP
/// ukázala 1. 1. 1970).
pub fn setric_s_casom(d: &Domov, v: &Vzhlad, mierka: f32, cas_znamy: bool) -> Kreslic {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let u = d.udaje();
    let (dx, dy) = posun_setrica(u.cas);
    let mut k = Kreslic::novy(W, H, mierka, 0x000000);
    // kvet: logo zväčšené a stlmené na 22 % (čierny bod okolo ostane čierny); H174: stlmený kvet je v pamäti pre
    // tému a mierku – kreslí sa raz, potom sa každú minútu len skopíruje (bod po bode to isté ako kreslený znova)
    let (ox, oy) = (((1180.0 + dx) * mierka) as usize, ((240.0 + dy) * mierka) as usize);
    KVET_SETRICA.with(|c| {
        let mut c = c.borrow_mut();
        let kluc = (t.meno, mierka.to_bits());
        if c.as_ref().is_none_or(|(kl, _, _)| *kl != kluc) {
            let mut kv = Kreslic::novy(640.0, 640.0, mierka, 0x000000);
            znak::kresli(&mut kv, Znak::Orchidea, t, 0.0, 0.0, 640.0);
            let stlmeny: Vec<u32> = kv.p.body.iter().map(|&b| zmiesaj(0x000000, b, 56)).collect();
            *c = Some((kluc, kv.p.sirka, stlmeny));
        }
        let Some((_, sirka, body)) = c.as_ref() else { return };
        for (r, riadok) in body.chunks(*sirka).enumerate() {
            let py = oy + r;
            if py >= k.p.vyska || ox >= k.p.sirka {
                break;
            }
            let n = riadok.len().min(k.p.sirka - ox);
            k.p.body[py * k.p.sirka + ox..py * k.p.sirka + ox + n].copy_from_slice(&riadok[..n]);
        }
    });
    let ozdoby = t.vyzdoba != Vyzdoba::Ziadna;
    let minuta = crate::vianoce::minuta(u.datum, u.cas);
    if !cas_znamy {
        // H174, H201: sneh (lupene, lístie …) aj bez hodín (posun s minútou)
        if ozdoby {
            orchidea_vzhlad::ozdoby::castice_setrica(&mut k, t.vyzdoba, minuta, &[]);
        }
        return k;
    }
    let hodiny = rez_hodin(st, 2.2);
    // tlmené sivé na čiernej (≥ 4,5 : 1); v téme s vysokým kontrastom farby témy (7 : 1)
    let (tlmena, tlmena2) = if t.vysoky_kontrast { (t.text, t.text_druhy) } else { (0x9A9EA6, 0x8A8E96) };
    // H174: pozdrav v tlmenom zlate (5,4 : 1 na čiernej), v téme s vysokým kontrastom farba hviezdy témy
    // H201: šetrič je vždy na čiernej – vo svetlej téme (tmavé zlato hviezdy) zlato Noci
    let hviezda = if t.tmava { t.hviezda } else { orchidea_vzhlad::tema::NOC.hviezda };
    let zlata = if t.vysoky_kontrast { t.hviezda } else { zmiesaj(hviezda, 0x000000, 90) };
    let (x, y) = (220.0 + dx, 520.0 + dy);
    let cas_text = cas(u.cas);
    let datum = texty::datum(j, u.datum);
    let riadok = riadok_pozdravu_a_menin(&k, j, t, u.datum, &u.meniny, W - st.okraj_x() - x - 4.0, st.popis);
    let zm = y + 80.0 + st.text.velkost + st.popis.velkost;
    if ozdoby {
        // H174, H201: častice mimo bloku textu (text ostane na čiernej – kontrast sa nemení)
        let sirka_menin = riadok.0.map_or(0.0, |p| k.sirka(p, st.popis))
            + riadok.1.as_deref().map_or(0.0, |m| k.sirka(m, st.popis));
        let w = k.sirka_cisel(&cas_text, hodiny).max(k.sirka(&datum, st.text) + 4.0).max(sirka_menin + 4.0);
        let (hore, dole) = (y - hodiny.velkost, zm - DOLE * st.popis.velkost);
        let blok = (x - 24.0, hore - 24.0, w + 48.0, dole - hore + 48.0);
        orchidea_vzhlad::ozdoby::castice_setrica(&mut k, t.vyzdoba, minuta, &[blok]);
    }
    k.cisla(&cas_text, x, y, hodiny, tlmena);
    k.text(&datum, x + 4.0, y + 40.0 + st.text.velkost, st.text, tlmena);
    kresli_pozdrav_a_meniny(&mut k, &riadok, x + 4.0, zm, st.popis, zlata, tlmena2);
    k
}

/// **H174 (d2 kontroly H183):** uvoľní stlmený kvet šetriča z pamäte (po skončení šetriča – 0,4 MB pri mierke 0,5,
/// 6,5 MB pri 4K); ďalší šetrič ho nakreslí znova.
pub fn zabudni_kvet_setrica() {
    KVET_SETRICA.with(|c| *c.borrow_mut() = None);
}

/// H174: stlmený kvet šetriča – kľúč (meno témy, mierka), strana v obrazových bodoch, body.
type KvetSetrica = ((&'static str, u32), usize, Vec<u32>);

thread_local! {
    /// H174: stlmený kvet šetriča (jeden – pri mierke 0,5 je to 0,4 MB).
    static KVET_SETRICA: std::cell::RefCell<Option<KvetSetrica>> = const { std::cell::RefCell::new(None) };
}

/// H174: farba pozdravu v riadku menín – zlato hviezdy témy, keď má voči ploche dosť kontrastu na text (tmavé
/// témy), inak akcent v texte.
fn farba_pozdravu(t: &Tema) -> orchidea_pismo::Farba {
    if orchidea_vzhlad::kontrast::pomer(t.hviezda, t.plocha) >= 5.0 { t.hviezda } else { t.akcent_v_texte }
}

/// H174: riadok menín s pozdravom vianočného vzhľadu ([`crate::vianoce::pozdrav_v_teme`]) – (pozdrav, zvyšok
/// riadku): „Veselé Vianoce“ + „ · Meniny: Adam, Eva“. Keď sa celý nezmestí do `sirka`: pozdrav a prvá skupina
/// menín; inak **meniny ako bez pozdravu** (meniny majú prednosť – 26. 12. Štefan). V deň bez mien len pozdrav.
/// Bez pozdravu (bežná téma, iný deň) presne [`riadok_menin`].
#[allow(clippy::too_many_arguments)]
fn riadok_pozdravu_a_menin(
    k: &Kreslic,
    j: Jazyk,
    t: &Tema,
    datum: crate::udalosti::Datum,
    m: &[crate::udalosti::Meniny],
    sirka: f32,
    rez: Rez,
) -> (Option<&'static str>, Option<String>) {
    let bez = || (None, riadok_menin(k, j, m, sirka, rez));
    let Some(kl) = crate::vianoce::pozdrav_v_teme(t, datum) else { return bez() };
    let p = texty::text(j, kl);
    let wp = k.sirka(p, rez);
    if wp > sirka {
        return bez();
    }
    let Some(cely) = texty::meniny(j, m) else { return (Some(p), None) };
    let s = format!(" · {cely}");
    if wp + k.sirka(&s, rez) <= sirka {
        return (Some(p), Some(s));
    }
    if let Some(prva) = m.iter().position(|s| !s.mena.is_empty())
        && let Some(kratky) = texty::meniny(j, &m[prva..=prva])
    {
        let s = format!(" · {kratky}");
        if wp + k.sirka(&s, rez) <= sirka {
            return (Some(p), Some(s));
        }
        // prvá skupina skrátená „…“, keď z nej ostane aspoň začiatok mena (6. 1. CZ: Baltazar, Kašpar, Melichar)
        let s = crate::s3::detail::skrat(k, &s, sirka - wp, rez);
        let navestie = texty::text_s(j, "domov.meniny", &[("mena", "")]).chars().count();
        if s.chars().count() >= 3 + navestie + 4 {
            return (Some(p), Some(s));
        }
    }
    bez()
}

/// H174: nakreslí riadok z [`riadok_pozdravu_a_menin`] – pozdrav vo farbe `f_pozdravu`, za ním meniny vo `f_menin`.
#[allow(clippy::too_many_arguments)]
fn kresli_pozdrav_a_meniny(
    k: &mut Kreslic,
    riadok: &(Option<&'static str>, Option<String>),
    x: f32,
    zakladna: f32,
    rez: Rez,
    f_pozdravu: orchidea_pismo::Farba,
    f_menin: orchidea_pismo::Farba,
) {
    let mut x = x;
    if let Some(p) = riadok.0 {
        x = k.text(p, x, zakladna, rez, f_pozdravu);
    }
    if let Some(m) = &riadok.1 {
        k.text(m, x, zakladna, rez, f_menin);
    }
}

/// Riadok menín do šírky `sirka`: všetky skupiny („Name day: Ondřej · SK Ondrej, Andrej“), keď sa nezmestia, len
/// prvá skupina, nakoniec skrátený s výpustkou (A 7436241818 – v angličtine pri bežnom písme presahoval).
fn riadok_menin(
    k: &Kreslic,
    j: Jazyk,
    m: &[crate::udalosti::Meniny],
    sirka: f32,
    rez: Rez,
) -> Option<String> {
    let cely = texty::meniny(j, m)?;
    if k.sirka(&cely, rez) <= sirka {
        return Some(cely);
    }
    let prva = m.iter().position(|s| !s.mena.is_empty())?;
    let kratky = texty::meniny(j, &m[prva..=prva])?;
    if k.sirka(&kratky, rez) <= sirka {
        return Some(kratky);
    }
    Some(crate::s3::detail::skrat(k, &kratky, sirka, rez))
}

//! Kreslenie domovskej obrazovky TV (Domov) do plátna – obraz pre KMS (zobrazenie robí správca systému (KLÍČ)).
//!
//! Kreslí sa z modelu [`Domov`] (údaje, rozloženie a zameranie) – polohy prvkov sú tie isté ako pri pohybe
//! zamerania. Texty idú cez katalóg ([`crate::texty`]); prvky vzhľadu z `vzhlad::prvky_tv`. Pozadie je statické –
//! systém ho môže uložiť a pri zmene zamerania prekresliť len oblasť z [`crate::Akcia::Prekresli`].
//!
//! Usporiadanie podľa stupnice v modeli: Mozaika pri menšom a bežnom písme, po radoch pri väčšom a najväčšom.

use crate::domov::{
    Domov, IKONA_APLIKACIE, POLOZKY_SYSTEMU, PrvokDomova, SIRKA_POLOZKY_VEDLA, Usporiadanie, bunka_aplikacie,
    panely, polozka_systemu, polozka_zdroja, tlacidlo_vypnut,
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
fn popis_aplikacie(k: &Kreslic, d: &Domov, j: Jazyk, a: Aplikacia, bunka: f32, rez: Rez) -> String {
    match d.vlastne_meno(a) {
        Some(m) => crate::s3::detail::skrat(k, m, bunka - 8.0, rez),
        None => texty::aplikacia(j, a).to_string(),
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
        None => {
            let n = d.prvky()[..i].iter().filter(|(p, _)| matches!(p, PrvokDomova::Aplikacia(_))).count();
            bunka_aplikacie(d.stupnica(), n).1
        }
    };
    let w = k.sirka(text, rez);
    let meno = popis_aplikacie(k, d, j, a, bunka, rez);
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
            let p = panely(d.stupnica())[0];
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

fn nahlad(d: &Domov, i: usize) -> Option<Obrazok<'_>> {
    d.udaje().pokracovanie.get(i)?.nahlad.as_ref().map(|(body, w, h)| Obrazok { body, w: *w, h: *h })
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
    let vyrez = if d.potvrdenie_vypnutia().is_some() {
        // okno „Vypnúť?“ stmaví celý Domov – kreslí sa všetko ako doteraz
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
    /// Mozaika: prvok `i` z `Domov::prvky` (aplikácia, Pridať modul, Počasie, karta, položka Systému, Vypnúť)
    Prvok { i: usize, z: bool },
    /// Mozaika: panel Dnes (hodiny, dátum, meniny)
    Dnes,
    /// Mozaika: zdroj č. `i` z `DruhZdroja::VSETKY` (nepripojený tlmene)
    Zdroj { i: usize, z: bool },
    /// po radoch: hlavička (hodiny, počasie, dátum, meniny); `z` – zamerané Počasie
    Hlavicka { z: bool },
    /// po radoch: nadpis skupiny č. `i`
    Nadpis(usize),
    /// po radoch: nepripojený zdroj č. `i` z rozloženia (tlmene)
    TlmenyZdroj(usize),
    /// po radoch: prvok `i` z rozloženia – celý rad je na obrazovke
    Rad { i: usize, z: bool },
    /// po radoch: prvok `i` z rozloženia – rad len naznačený (ikona či obrázok bez textu, stlmené)
    Naznaceny(usize),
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
        Kus::Prvok { i, .. } if d.prvky()[i].0 == PrvokDomova::Pocasie => (kus, 0, 0, pocasie),
        Kus::Prvok { .. } | Kus::Zdroj { .. } => (kus, 0, 0, 0),
        _ => (kus, 0, posun, 0),
    }
}

/// Kusy Domova v poradí kreslenia a ich rozsah (body) – pri Mozaike podľa neho kreslenie výrezu vyberá prvky.
fn kusy(d: &Domov) -> Vec<(Kus, Obdlznik)> {
    let mut v = Vec::new();
    let zamerany = d.zamerany();
    let index = |p: PrvokDomova| d.prvky().iter().position(|(q, _)| *q == p);
    if d.usporiadanie() == Usporiadanie::Mozaika {
        let [_, dn, _, _, _, _] = panely(d.stupnica());
        let prvok = |v: &mut Vec<(Kus, Obdlznik)>, i: usize| {
            v.push((Kus::Prvok { i, z: d.prvky()[i].0 == zamerany }, d.rozsah(i)))
        };
        for (i, (p, _)) in d.prvky().iter().enumerate() {
            if matches!(p, PrvokDomova::Aplikacia(_)) {
                prvok(&mut v, i);
            }
        }
        if let Some(i) = index(PrvokDomova::PridatModul) {
            prvok(&mut v, i);
        }
        v.push((Kus::Dnes, dn));
        if let Some(i) = index(PrvokDomova::Pocasie) {
            prvok(&mut v, i);
        }
        for (i, (p, _)) in d.prvky().iter().enumerate() {
            if matches!(p, PrvokDomova::Pokracovat(_)) {
                prvok(&mut v, i);
            }
        }
        for (i, dz) in DruhZdroja::VSETKY.iter().enumerate() {
            let o = polozka_zdroja(d.stupnica(), i);
            let z = zamerany == PrvokDomova::Zdroj(*dz);
            v.push((
                Kus::Zdroj { i, z },
                Obdlznik::novy(o.x - 16.0, o.y - 16.0, SIRKA_POLOZKY_VEDLA, o.h + 32.0),
            ));
        }
        for a in POLOZKY_SYSTEMU.iter().chain([&Aplikacia::Vypnut]) {
            if let Some(i) = index(PrvokDomova::System(*a)) {
                prvok(&mut v, i);
            }
        }
        return v;
    }
    let Some(r) = d.rozlozenie_riadkov() else { return v };
    let (u, posun) = (d.udaje(), d.posun());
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
    for (i, (dz, _, rad)) in r.zdroje.iter().enumerate() {
        let pripojeny = u.zdroje.iter().any(|(q, p)| q == dz && *p);
        if !pripojeny && cely(*rad) {
            v.push((Kus::TlmenyZdroj(i), pas(*rad)));
        }
    }
    for (i, (p, _, rad)) in r.prvky.iter().enumerate() {
        if cely(*rad) {
            // Počasie kreslí hlavička
            if *p != PrvokDomova::Pocasie {
                v.push((Kus::Rad { i, z: *p == zamerany }, pas(*rad)));
            }
        } else if naznaceny(*rad) && !matches!(p, PrvokDomova::PridatModul | PrvokDomova::Pocasie) {
            v.push((Kus::Naznaceny(i), pas(*rad)));
        }
    }
    v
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
    let nadpisy = [
        Some("domov.aplikacie"),
        None,
        None,
        Some("domov.pokracovat"),
        Some("domov.zdroje"),
        Some("domov.system"),
    ];
    for (p, n) in panely(d.stupnica()).iter().zip(nadpisy) {
        prvky_tv::panel(k, t, p.x, p.y, p.w, p.h, n.map(|n| texty::text(j, n)), st.text);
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
    let [_, dn, po, _, _, _] = panely(d.stupnica());
    match kus {
        Kus::Prvok { i, z } => {
            let (p, o) = d.prvky()[i];
            match p {
                PrvokDomova::Aplikacia(a) => {
                    // bunka podľa poradia medzi aplikáciami
                    let n =
                        d.prvky()[..i].iter().filter(|(p, _)| matches!(p, PrvokDomova::Aplikacia(_))).count();
                    let (_, bunka) = bunka_aplikacie(d.stupnica(), n);
                    // vlastné meno a ikona z karty vlastníka (`Domov::nastav_dlazdicu`), inak naše
                    let popis = popis_aplikacie(k, d, j, a, bunka, st.popis);
                    let ikona = d.ikona_aplikacie(a);
                    prvky_tv::aplikacia_s_ikonou(
                        k, t, a, ikona, &popis, o.x, o.y, o.w, bunka, st.popis, z, None,
                    );
                    podnazov(k, d, t, j, i, z);
                }
                PrvokDomova::PridatModul => {
                    pridat_modul(k, t, st, j, o, bunka_aplikacie(d.stupnica(), 7).1, z)
                }
                PrvokDomova::Pocasie => {
                    pocasie(k, t, st, j, &u.pocasie, po);
                    if z {
                        zameranie(k, t, po.x, po.y, po.w, po.h, 24.0);
                    }
                }
                PrvokDomova::Pokracovat(f) => {
                    let fi = &u.pokracovanie[f];
                    let rez = if f == 0 { st.text } else { st.popis };
                    prvky_tv::karta(k, t, nahlad(d, f), &fi.nazov, fi.postup, o.x, o.y, o.w, o.h, rez, z);
                }
                // Vypnúť vpravo hore, obsah zarovnaný vpravo
                PrvokDomova::System(Aplikacia::Vypnut) => {
                    let o = tlacidlo_vypnut(d.stupnica());
                    let popis = texty::aplikacia(j, Aplikacia::Vypnut);
                    let x = o.x + o.w - (o.h + 14.0 + k.sirka(popis, st.popis));
                    prvky_tv::polozka_vedla(k, t, Aplikacia::Vypnut, popis, x, o.y, o.h, st.popis, z, false);
                }
                PrvokDomova::System(a) => {
                    let n = POLOZKY_SYSTEMU.iter().position(|b| *b == a).unwrap_or(0);
                    let o = polozka_systemu(d.stupnica(), n);
                    prvky_tv::polozka_vedla(
                        k,
                        t,
                        a,
                        texty::aplikacia(j, a),
                        o.x,
                        o.y,
                        o.h,
                        st.popis,
                        z,
                        false,
                    );
                }
                // zdroje kreslí `Kus::Zdroj` (aj nepripojené)
                PrvokDomova::Zdroj(_) => {}
            }
        }
        // Dnes (prekreslí sa raz za minútu)
        Kus::Dnes => {
            znak::kresli(k, Znak::Orchidea, t, dn.x + dn.w - 32.0 - 48.0, dn.y + 32.0, 48.0);
            // meniny pri dolnom okraji panela; pri väčšej mierke (menší televízor alebo voľba písma) by dátum pod
            // hodinami zasiahol do menín – hodiny sa vtedy zmenšia (vlastník 5. 12. na 05: „dátum prekrýva meno
            // a meniny“)
            let zm = dn.y + dn.h - 28.0;
            let mut nasobok = 1.4f32;
            let (hodiny, zd) = loop {
                let h = rez_hodin(st, nasobok);
                let zd = dn.y + 32.0 + h.velkost + 24.0 + st.text.velkost;
                if zd - DOLE * st.text.velkost <= zm - HORE * st.popis.velkost || nasobok <= 0.8 {
                    break (h, zd);
                }
                nasobok -= 0.05;
            };
            k.cisla(&cas(u.cas), dn.x + 32.0, dn.y + 32.0 + hodiny.velkost, hodiny, t.text);
            let datum = texty::datum(j, u.datum);
            k.text(&datum, dn.x + 32.0, zd, st.text, t.text);
            let riadok = riadok_pozdravu_a_menin(k, j, t, u.datum, &u.meniny, dn.w - 32.0 - 20.0, st.popis);
            kresli_pozdrav_a_meniny(k, &riadok, dn.x + 32.0, zm, st.popis, farba_pozdravu(t), t.text_druhy);
        }
        // Zdroje – nepripojené tlmene (nedajú sa zamerať)
        Kus::Zdroj { i, z } => {
            let dz = DruhZdroja::VSETKY[i];
            let o = polozka_zdroja(d.stupnica(), i);
            let pripojeny = u.zdroje.iter().any(|(q, p)| *q == dz && *p);
            // H242: „USB zariadenie“ je dlhšie ako „USB kľúč“ – popis najviac po koniec rozsahu položky (rámik
            // zameranej siaha 18 bodov za popis; nesmie prečnievať mimo prekreslenej oblasti ani k susednej ikone);
            // keď sa nezmestí (veľké písmo, malý televízor), len „USB“ (ikona hovorí zvyšok)
            let najviac = SIRKA_POLOZKY_VEDLA - 16.0 - o.h - 14.0 - 20.0;
            let cely = texty::aplikacia(j, dz.ikona());
            let popis = if k.sirka(cely, st.popis) <= najviac {
                cely.to_string()
            } else if dz == DruhZdroja::UsbKluc {
                prvky_tv::skrat_na(k, texty::text(j, "aplikacia.usb_kluc_kratko"), najviac, st.popis)
            } else {
                prvky_tv::skrat_na(k, cely, najviac, st.popis)
            };
            prvky_tv::polozka_vedla(k, t, dz.ikona(), &popis, o.x, o.y, o.h, st.popis, z, !pripojeny);
        }
        _ => {}
    }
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
            pocasie_v_hlavicke(k, t, st, j, &u.pocasie, Obdlznik::novy(po.x, po.y - posun, po.w, po.h));
            if z {
                zameranie(k, t, po.x - 12.0, po.y - posun - 8.0, po.w + 12.0, po.h + 8.0, R_VELKE);
            }
            k.text(&texty::datum(j, u.datum), st.okraj_x(), r.zaklad_datumu - posun, st.text, t.text);
            // H174: s pozdravom celá šírka bezpečnej plochy (riadok menín je vždy pod blokom počasia), inak ako doteraz
            let sirka = if crate::vianoce::pozdrav_v_teme(t, u.datum).is_some() {
                W - 2.0 * st.okraj_x()
            } else {
                r.pocasie.x - 24.0 - st.okraj_x()
            };
            let riadok = riadok_pozdravu_a_menin(k, j, t, u.datum, &u.meniny, sirka, st.popis);
            let z = r.zaklad_menin - posun;
            kresli_pozdrav_a_meniny(k, &riadok, st.okraj_x(), z, st.popis, farba_pozdravu(t), t.text_druhy);
            if let Some(p) = u.pocasie.udaje() {
                let zdroj = format!("{} · {}", p.obec, texty::text(j, "pocasie.zdroj_kratko"));
                k.text(&zdroj, st.okraj_x(), r.zaklad_zdroja - posun, st.popis, t.text_druhy);
            }
        }
        Kus::Nadpis(i) => {
            let (tx, z, _) = r.nadpisy[i];
            k.text(texty::text(j, tx), st.okraj_x(), z - posun, st.text, t.text);
        }
        // nepripojené zdroje – tlmene, nedajú sa zamerať
        Kus::TlmenyZdroj(i) => {
            let (dz, o, _) = r.zdroje[i];
            let o = Obdlznik::novy(o.x, o.y - posun, o.w, o.h);
            let popis = texty::aplikacia(j, dz.ikona());
            prvky_tv::aplikacia(
                k,
                t,
                dz.ikona(),
                popis,
                o.x,
                o.y,
                o.w,
                r.bunka,
                st.popis,
                false,
                Some(t.text_vypnuty),
            );
            k.obdlznik_a(o.x - 2.0, o.y - 2.0, o.w + 4.0, o.h + 4.0, o.w * 0.24, 0x000000, 150.0);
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
                        popis_aplikacie(k, d, j, a, r.bunka, st.popis)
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
                PrvokDomova::Zdroj(dz) => {
                    let popis = texty::aplikacia(j, dz.ikona());
                    prvky_tv::aplikacia(k, t, dz.ikona(), popis, o.x, o.y, o.w, r.bunka, st.popis, z, None);
                }
                PrvokDomova::PridatModul => pridat_modul(k, t, st, j, o, r.bunka, z),
                PrvokDomova::Pokracovat(f) => {
                    let fi = &u.pokracovanie[f];
                    prvky_tv::karta(
                        k,
                        t,
                        nahlad(d, f),
                        &fi.nazov,
                        fi.postup,
                        o.x,
                        o.y,
                        o.w,
                        o.h,
                        st.popis,
                        z,
                    );
                }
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
                PrvokDomova::Zdroj(dz) => ikony_aplikacii::kresli(k, dz.ikona(), o.x, o.y, o.w, false),
                PrvokDomova::Pokracovat(f) => {
                    if let Some(n) = nahlad(d, f) {
                        k.obraz(n.body, n.w, n.h, o.x, o.y, o.w, o.h, R_VELKE);
                    }
                }
                PrvokDomova::PridatModul | PrvokDomova::Pocasie => return,
            }
            k.obdlznik_a(o.x - 8.0, o.y - 8.0, o.w + 16.0, o.h + 16.0, R_VELKE, 0x000000, 150.0);
        }
        _ => {}
    }
}

/// Počasie v hlavičke (po radoch): symbol, teplota, stav, potom dni predpovede, koľko sa zmestí do šírky bloku.
fn pocasie_v_hlavicke(k: &mut Kreslic, t: &Tema, st: &StupnicaTv, j: Jazyk, p: &PocasieDomova, po: Obdlznik) {
    let r = |b: f32| st.rozmer(b);
    let ik = r(80.0);
    let tz = po.y + r(8.0) + st.nadpis.velkost;
    let Some(p) = p.udaje() else {
        prvky_tv::pocasie(k, StavPocasia::Zamracene, po.x, po.y + r(4.0), ik, t.text_druhy, t.text_druhy);
        k.text(texty::text(j, "pocasie.nadpis"), po.x + ik + r(16.0), tz, st.nadpis, t.text);
        let y = tz + st.popis.velkost + r(16.0);
        let w = po.x + po.w - (po.x + ik + r(16.0));
        let s = popis_bez_udajov(k, j, p, w, st.popis);
        k.text(&s, po.x + ik + r(16.0), y, st.popis, t.text_druhy);
        return;
    };
    prvky_tv::pocasie(k, p.stav, po.x, po.y + r(4.0), ik, t.text, t.hviezda);
    let tx = po.x + ik + r(16.0);
    let x1 = k.cisla(&texty::teplota(p.teplota_c), tx, tz, st.nadpis, t.text);
    let x2 =
        k.text(texty::stav_pocasia(j, p.stav), tx, tz + st.popis.velkost + r(16.0), st.popis, t.text_druhy);
    let mut x = x1.max(x2) + r(40.0);
    let koniec = po.x + po.w;
    for den in p.predpoved.iter().take(3) {
        let (dt, tt) = (texty::den_kratko(j, den.den_v_tyzdni), texty::teploty(den.max_c, den.min_c));
        let w = k.sirka(dt, st.popis).max(k.sirka_cisel(&tt, st.popis)).max(r(52.0));
        if x + w > koniec {
            break;
        }
        k.text(dt, x, po.y + st.popis.velkost, st.popis, t.text_druhy);
        prvky_tv::pocasie(
            k,
            den.stav,
            x - r(4.0),
            po.y + st.popis.velkost + r(8.0),
            r(52.0),
            t.text_druhy,
            t.hviezda,
        );
        k.cisla(&tt, x, po.y + st.popis.velkost + r(64.0) + st.popis.velkost, st.popis, t.text);
        x += w + r(28.0);
    }
}

/// Miesto na ďalší modul (prerušovaný rámik s plusom).
#[allow(clippy::too_many_arguments)]
fn pridat_modul(k: &mut Kreslic, t: &Tema, st: &StupnicaTv, j: Jazyk, o: Obdlznik, bunka: f32, z: bool) {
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
    for (i, r) in prvky_tv::dva_riadky(k, popis, bunka - 8.0, st.popis).iter().enumerate() {
        let sw = k.sirka(r, st.popis);
        let zakladna =
            y + s + st.popis.velkost + if z { 28.0 } else { 20.0 } + i as f32 * (st.popis.velkost + 12.0);
        k.text(r, x + (s - sw) / 2.0, zakladna, st.popis, if z { t.text } else { t.text_druhy });
    }
}

/// Panel Počasie: teraz + 3 dni a zdroj, alebo výzva na zadanie miesta (nič sa neposiela).
/// Riadok pod nadpisom Počasia bez údajov: výzva na zadanie miesta, alebo obec a čakanie na údaje.
fn popis_bez_udajov(
    k: &Kreslic,
    j: Jazyk,
    p: &PocasieDomova,
    w: f32,
    rez: orchidea_vzhlad::miery::Rez,
) -> String {
    match p {
        PocasieDomova::Caka(obec) => {
            let caka = texty::text(j, "pocasie.caka");
            let s = format!("{obec} · {caka}");
            if k.sirka(&s, rez) <= w { s } else { caka.to_string() }
        }
        _ => texty::text(j, "pocasie.nastavit").to_string(),
    }
}

fn pocasie(k: &mut Kreslic, t: &Tema, st: &StupnicaTv, j: Jazyk, pd: &PocasieDomova, po: Obdlznik) {
    let Some(p) = pd.udaje() else {
        prvky_tv::pocasie(
            k,
            StavPocasia::Zamracene,
            po.x + 24.0,
            po.y + 12.0,
            88.0,
            t.text_druhy,
            t.text_druhy,
        );
        k.text(
            texty::text(j, "pocasie.nadpis"),
            po.x + 128.0,
            po.y + 24.0 + st.nadpis.velkost,
            st.nadpis,
            t.text,
        );
        let y = po.y + 24.0 + st.nadpis.velkost + 40.0;
        let s = popis_bez_udajov(k, j, pd, po.x + po.w - 24.0 - (po.x + 128.0), st.popis);
        k.text(&s, po.x + 128.0, y, st.popis, t.text_druhy);
        return;
    };
    prvky_tv::pocasie(k, p.stav, po.x + 24.0, po.y + 12.0, 88.0, t.text, t.hviezda);
    k.cisla(&texty::teplota(p.teplota_c), po.x + 128.0, po.y + 24.0 + st.nadpis.velkost, st.nadpis, t.text);
    let riadok = format!("{} · {}", texty::stav_pocasia(j, p.stav), p.obec);
    let y = po.y + 24.0 + st.nadpis.velkost + 40.0;
    k.text(&riadok, po.x + 128.0, y, st.popis, t.text_druhy);
    // predpoveď: stĺpce podľa skutočnej šírky textov (dni a teploty sa v jazykoch líšia); čo sa nezmestí, nekreslí sa
    let (y, koniec) = (po.y + 128.0, po.x + po.w - 32.0);
    let z = zakladna_v_strede(y, 48.0, st.popis);
    let mut x = po.x + 32.0;
    for den in p.predpoved.iter().take(3) {
        let (dt, tt) = (texty::den_kratko(j, den.den_v_tyzdni), texty::teploty(den.max_c, den.min_c));
        let sirka = 52.0 + k.sirka(dt, st.popis) + 10.0 + k.sirka_cisel(&tt, st.popis);
        if x + sirka > koniec {
            break;
        }
        prvky_tv::pocasie(k, den.stav, x - 4.0, y, 48.0, t.text_druhy, t.hviezda);
        let x2 = k.text(dt, x + 52.0, z, st.popis, t.text_druhy) + 10.0;
        x = k.cisla(&tt, x2, z, st.popis, t.text) + 36.0;
    }
    k.text(texty::text(j, "pocasie.zdroj_kratko"), po.x + 32.0, po.y + po.h - 28.0, st.popis, t.text_druhy);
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
    prvky_tv::pocasie(
        &mut k,
        StavPocasia::Polojasno,
        x + p - r(8.0),
        y + r(28.0),
        r(88.0),
        t.text,
        t.hviezda,
    );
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

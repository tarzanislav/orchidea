//! Kreslenie domovskej obrazovky TV (Domov) do plátna – obraz pre KMS (zobrazenie robí správca systému (KLÍČ)).
//!
//! Kreslí sa z modelu [`Domov`] (údaje, rozloženie a zameranie) – polohy prvkov sú tie isté ako pri pohybe
//! zamerania. Texty idú cez katalóg ([`crate::texty`]); prvky vzhľadu z `vzhlad::prvky_tv`. Pozadie je statické –
//! systém ho môže uložiť a pri zmene zamerania prekresliť len oblasť z [`crate::Akcia::Prekresli`].
//!
//! Usporiadanie podľa stupnice v modeli: Mozaika pri menšom a bežnom písme, po radoch pri väčšom a najväčšom.

use crate::domov::{
    Domov, IKONA_APLIKACIE, POLOZKY_SYSTEMU, PrvokDomova, Usporiadanie, bunka_aplikacie, panely,
    polozka_systemu, polozka_zdroja, tlacidlo_vypnut,
};
use crate::navigacia::Obdlznik;
use crate::pocasie::{OknoPocasia, ZameranieOkna, prvy_viditelny};
use crate::texty::{self, Jazyk};
use crate::udalosti::{Cas, DruhZdroja, PocasieDomova};
use orchidea_pismo::{DOLE, HORE, Platno, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::ikony_aplikacii::{self, Aplikacia};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R, R_VELKE, Rez, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};
use orchidea_vzhlad::prvky_tv::{self, Obrazok, PozadieDomova, StavPocasia, rez_hodin, zameranie};
use orchidea_vzhlad::tema::{CLONA_OBRAZU, Tema};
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

fn nahlad(d: &Domov, i: usize) -> Option<Obrazok<'_>> {
    d.udaje().pokracovanie.get(i)?.nahlad.as_ref().map(|(body, w, h)| Obrazok { body, w: *w, h: *h })
}

/// Statický podklad Domova (pozadie a pri Mozaike sklenené panely s nadpismi) – kreslí sa raz a uloží; pri zmene
/// zamerania sa naň nakreslia len prvky v oblasti ([`oblast`]) – chladný systém.
#[derive(Debug)]
pub struct Podklad {
    k: Kreslic,
    zaklad: Vec<u32>,
    kluc: KlucPodkladu,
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
        riadky: d.usporiadanie() == Usporiadanie::Riadky,
    }
}

/// Nakreslí statický podklad Domova v mierke `mierka` (1 = 1920 × 1080, 2 = 4K).
pub fn podklad(d: &Domov, v: &Vzhlad, mierka: f32) -> Podklad {
    let mut k = Kreslic::novy(W, H, mierka, v.tema.okolie);
    prvky_tv::pozadie_domova(&mut k, v.tema, v.pozadie, nahlad(d, film(d)));
    if d.usporiadanie() == Usporiadanie::Mozaika {
        mozaika_podklad(&mut k, d, v);
    }
    let zaklad = k.p.body.clone();
    Podklad { k, zaklad, kluc: kluc_podkladu(d, v, mierka) }
}

/// Domovská obrazovka TV celá v mierke `mierka` (1 = 1920 × 1080, 2 = 4K).
pub fn domov(d: &Domov, v: &Vzhlad, mierka: f32) -> Kreslic {
    let mut p = podklad(d, v, mierka);
    kresli_obsah_v(&mut p.k, d, v, &|_| true);
    p.k
}

/// Prekreslí len oblasť `o` (z `Akcia::Prekresli`, body) na uložený podklad a vráti **skutočne prekreslený
/// obdĺžnik** (body) a jeho obraz. Keď sa podklad musel nakresliť znova (iná téma, jazyk, stupnica alebo film
/// v pozadí 2), vráti celú obrazovku. Výrez je bod po bode rovnaký ako ten istý kus z [`domov`].
pub fn oblast(d: &Domov, v: &Vzhlad, p: &mut Podklad, o: Obdlznik) -> (Obdlznik, Platno) {
    let mierka = p.kluc.mierka;
    let mut o = o;
    if kluc_podkladu(d, v, mierka) != p.kluc {
        *p = podklad(d, v, mierka);
        o = Obdlznik::novy(0.0, 0.0, W, H);
    } else {
        p.k.p.body.copy_from_slice(&p.zaklad);
    }
    kresli_obsah_v(&mut p.k, d, v, &|r: Obdlznik| {
        r.x < o.x + o.w && r.x + r.w > o.x && r.y < o.y + o.h && r.y + r.h > o.y
    });
    // výrez v bodoch plátna (zaokrúhlený von)
    let (pw, ph) = (p.k.p.sirka, p.k.p.vyska);
    let x0 = ((o.x * mierka).floor().max(0.0) as usize).min(pw);
    let y0 = ((o.y * mierka).floor().max(0.0) as usize).min(ph);
    let x1 = (((o.x + o.w) * mierka).ceil().max(0.0) as usize).min(pw);
    let y1 = (((o.y + o.h) * mierka).ceil().max(0.0) as usize).min(ph);
    let mut vyrez = Platno::nove(x1 - x0, y1 - y0, 0);
    for r in y0..y1 {
        vyrez.body[(r - y0) * (x1 - x0)..(r - y0 + 1) * (x1 - x0)]
            .copy_from_slice(&p.k.p.body[r * pw + x0..r * pw + x1]);
    }
    let skutocna = Obdlznik::novy(
        x0 as f32 / mierka,
        y0 as f32 / mierka,
        (x1 - x0) as f32 / mierka,
        (y1 - y0) as f32 / mierka,
    );
    (skutocna, vyrez)
}

fn kresli_obsah(k: &mut Kreslic, d: &Domov, v: &Vzhlad) {
    if d.usporiadanie() == Usporiadanie::Mozaika {
        mozaika_podklad(k, d, v);
    }
    kresli_obsah_v(k, d, v, &|_| true);
}

/// Obsah Domova (bez podkladu) – len prvky, ktorých rozsah splní `vidno`; navrchu okno „Vypnúť?“, ak je otvorené.
fn kresli_obsah_v(k: &mut Kreslic, d: &Domov, v: &Vzhlad, vidno: &dyn Fn(Obdlznik) -> bool) {
    match d.usporiadanie() {
        Usporiadanie::Mozaika => kresli_mozaiku(k, d, v, vidno),
        // po radoch sa pri posune prekresľuje celé – kreslí sa všetko
        Usporiadanie::Riadky => kresli_riadky(k, d, v),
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
    let w = r(960.0).min(W - 2.0 * TV_OKRAJ_X);
    let p = r(48.0);
    let otazka = prvky_tv::zalom(k, texty::text(j, "domov.vypnut_otazka"), w - 2.0 * p, st.nadpis);
    let popis = prvky_tv::zalom(k, texty::text(j, "domov.vypnut_popis"), w - 2.0 * p, st.text);
    let (rn, rt) = (prvky_tv::rozstup_riadkov(st.nadpis), prvky_tv::rozstup_riadkov(st.text));
    let th = r(72.0).max((orchidea_pismo::HORE - orchidea_pismo::DOLE) * st.text.velkost + r(16.0));
    let h = 2.0 * p + otazka.len() as f32 * rn + r(16.0) + popis.len() as f32 * rt + r(32.0) + th;
    let (x, y) = ((W - w) / 2.0, ((H - h) / 2.0).max(TV_OKRAJ_Y));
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
    for (p, n) in panely().iter().zip(nadpisy) {
        prvky_tv::panel(k, t, p.x, p.y, p.w, p.h, n.map(|n| texty::text(j, n)), st.text);
    }
}

fn kresli_mozaiku(k: &mut Kreslic, d: &Domov, v: &Vzhlad, vidno: &dyn Fn(Obdlznik) -> bool) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let u = d.udaje();
    let [_, dn, po, _, _, _] = panely();
    let zamerany = d.zamerany();
    let rozsah = |p: PrvokDomova| d.prvky().iter().position(|(q, _)| *q == p).map(|i| d.rozsah(i));
    // Aplikácie
    for (i, (p, o)) in d.prvky().iter().filter(|(p, _)| matches!(p, PrvokDomova::Aplikacia(_))).enumerate() {
        let PrvokDomova::Aplikacia(a) = p else { continue };
        if !rozsah(*p).is_some_and(vidno) {
            continue;
        }
        let (_, bunka) = bunka_aplikacie(i);
        let popis = texty::aplikacia(j, *a);
        prvky_tv::aplikacia(k, t, *a, popis, o.x, o.y, o.w, bunka, st.popis, *p == zamerany, None);
    }
    if let Some((_, o)) = d.prvky().iter().find(|(p, _)| *p == PrvokDomova::PridatModul)
        && rozsah(PrvokDomova::PridatModul).is_some_and(vidno)
    {
        pridat_modul(k, t, st, j, *o, bunka_aplikacie(7).1, zamerany == PrvokDomova::PridatModul);
    }
    // Dnes (prekreslí sa raz za minútu)
    if vidno(dn) {
        znak::kresli(k, Znak::Orchidea, t, dn.x + dn.w - 32.0 - 48.0, dn.y + 32.0, 48.0);
        // meniny pri dolnom okraji panela; pri väčšej mierke (menší televízor alebo voľba písma) by dátum pod hodinami
        // zasiahol do menín – hodiny sa vtedy zmenšia (vlastník 5. 12. na 05: „dátum prekrýva meno a meniny“)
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
        if let Some(m) = riadok_menin(k, j, &u.meniny, dn.w - 32.0 - 20.0, st.popis) {
            k.text(&m, dn.x + 32.0, zm, st.popis, t.text_druhy);
        }
    }
    // Počasie
    if rozsah(PrvokDomova::Pocasie).is_some_and(vidno) {
        pocasie(k, t, st, j, &u.pocasie, po);
        if zamerany == PrvokDomova::Pocasie {
            zameranie(k, t, po.x, po.y, po.w, po.h, 24.0);
        }
    }
    // Pokračovať
    for (p, o) in d.prvky() {
        if let PrvokDomova::Pokracovat(i) = p
            && rozsah(*p).is_some_and(vidno)
        {
            let f = &u.pokracovanie[*i];
            let rez = if *i == 0 { st.text } else { st.popis };
            let z = *p == zamerany;
            prvky_tv::karta(k, t, nahlad(d, *i), &f.nazov, f.postup, o.x, o.y, o.w, o.h, rez, z);
        }
    }
    // Zdroje – nepripojené tlmene (nedajú sa zamerať)
    for (i, dz) in DruhZdroja::VSETKY.iter().enumerate() {
        let o = polozka_zdroja(i);
        if !vidno(Obdlznik::novy(o.x - 16.0, o.y - 16.0, 320.0, o.h + 32.0)) {
            continue;
        }
        let pripojeny = u.zdroje.iter().any(|(z, p)| z == dz && *p);
        let z = zamerany == PrvokDomova::Zdroj(*dz);
        let popis = texty::aplikacia(j, dz.ikona());
        prvky_tv::polozka_vedla(k, t, dz.ikona(), popis, o.x, o.y, o.h, st.popis, z, !pripojeny);
    }
    // Systém; Vypnúť vpravo hore, obsah zarovnaný vpravo
    for (i, a) in POLOZKY_SYSTEMU.iter().enumerate() {
        let o = polozka_systemu(i);
        if !rozsah(PrvokDomova::System(*a)).is_some_and(vidno) {
            continue;
        }
        let z = zamerany == PrvokDomova::System(*a);
        prvky_tv::polozka_vedla(k, t, *a, texty::aplikacia(j, *a), o.x, o.y, o.h, st.popis, z, false);
    }
    if rozsah(PrvokDomova::System(Aplikacia::Vypnut)).is_some_and(vidno) {
        let o = tlacidlo_vypnut();
        let popis = texty::aplikacia(j, Aplikacia::Vypnut);
        let x = o.x + o.w - (o.h + 14.0 + k.sirka(popis, st.popis));
        let z = zamerany == PrvokDomova::System(Aplikacia::Vypnut);
        prvky_tv::polozka_vedla(k, t, Aplikacia::Vypnut, popis, x, o.y, o.h, st.popis, z, false);
    }
}

/// Usporiadanie po radoch (väčšie písmo): hlavička, nadpisy skupín a prvky; rad, ktorý nie je celý v bezpečnej
/// ploche (nad ňou aj pod ňou), je len naznačený (ikony a obrázky bez textu, stlmené) – obsah pokračuje.
fn kresli_riadky(k: &mut Kreslic, d: &Domov, v: &Vzhlad) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let Some(r) = d.rozlozenie_riadkov() else { return };
    let (u, posun, zamerany) = (d.udaje(), d.posun(), d.zamerany());
    let (yh, yd) = (TV_OKRAJ_Y, H - TV_OKRAJ_Y);
    let cely = |rad: usize| {
        let (h, dn) = r.riadky[rad];
        h - posun >= yh - 0.5 && dn - posun <= yd + 0.5
    };
    let naznaceny = |rad: usize| {
        let (h, dn) = r.riadky[rad];
        !cely(rad) && dn - posun > yh && h - posun < H
    };
    // hlavička
    if cely(0) {
        k.cisla(&cas(u.cas), TV_OKRAJ_X, r.zaklad_hodin - posun, rez_hodin(st, 1.5), t.text);
        let po = r.pocasie;
        pocasie_v_hlavicke(k, t, st, j, &u.pocasie, Obdlznik::novy(po.x, po.y - posun, po.w, po.h));
        if zamerany == PrvokDomova::Pocasie {
            zameranie(k, t, po.x - 12.0, po.y - posun - 8.0, po.w + 12.0, po.h + 8.0, R_VELKE);
        }
        k.text(&texty::datum(j, u.datum), TV_OKRAJ_X, r.zaklad_datumu - posun, st.text, t.text);
        if let Some(m) = riadok_menin(k, j, &u.meniny, r.pocasie.x - 24.0 - TV_OKRAJ_X, st.popis) {
            k.text(&m, TV_OKRAJ_X, r.zaklad_menin - posun, st.popis, t.text_druhy);
        }
        if let Some(p) = u.pocasie.udaje() {
            let zdroj = format!("{} · {}", p.obec, texty::text(j, "pocasie.zdroj_kratko"));
            k.text(&zdroj, TV_OKRAJ_X, r.zaklad_zdroja - posun, st.popis, t.text_druhy);
        }
    }
    for (tx, z, rad) in &r.nadpisy {
        if cely(*rad) {
            k.text(texty::text(j, tx), TV_OKRAJ_X, z - posun, st.text, t.text);
        }
    }
    let tlmit = |k: &mut Kreslic, o: &Obdlznik| {
        k.obdlznik_a(o.x - 8.0, o.y - 8.0, o.w + 16.0, o.h + 16.0, R_VELKE, 0x000000, 150.0)
    };
    // nepripojené zdroje – tlmene, nedajú sa zamerať
    for (dz, o, rad) in &r.zdroje {
        let pripojeny = u.zdroje.iter().any(|(q, p)| q == dz && *p);
        if pripojeny || !cely(*rad) {
            continue;
        }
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
    for (p, o, rad) in &r.prvky {
        let o = Obdlznik::novy(o.x, o.y - posun, o.w, o.h);
        let z = *p == zamerany;
        if cely(*rad) {
            match p {
                PrvokDomova::Pocasie => {}
                PrvokDomova::Aplikacia(a) | PrvokDomova::System(a) => {
                    let popis = texty::aplikacia(j, *a);
                    prvky_tv::aplikacia(k, t, *a, popis, o.x, o.y, o.w, r.bunka, st.popis, z, None);
                }
                PrvokDomova::Zdroj(dz) => {
                    let popis = texty::aplikacia(j, dz.ikona());
                    prvky_tv::aplikacia(k, t, dz.ikona(), popis, o.x, o.y, o.w, r.bunka, st.popis, z, None);
                }
                PrvokDomova::PridatModul => pridat_modul(k, t, st, j, o, r.bunka, z),
                PrvokDomova::Pokracovat(i) => {
                    let f = &u.pokracovanie[*i];
                    prvky_tv::karta(k, t, nahlad(d, *i), &f.nazov, f.postup, o.x, o.y, o.w, o.h, st.popis, z);
                }
            }
        } else if naznaceny(*rad) {
            match p {
                PrvokDomova::Aplikacia(a) | PrvokDomova::System(a) => {
                    ikony_aplikacii::kresli(k, *a, o.x, o.y, o.w, false)
                }
                PrvokDomova::Zdroj(dz) => ikony_aplikacii::kresli(k, dz.ikona(), o.x, o.y, o.w, false),
                PrvokDomova::Pokracovat(i) => {
                    if let Some(n) = nahlad(d, *i) {
                        k.obraz(n.body, n.w, n.h, o.x, o.y, o.w, o.h, R_VELKE);
                    }
                }
                PrvokDomova::PridatModul | PrvokDomova::Pocasie => continue,
            }
            tlmit(k, &o);
        }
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
    format!("{:02}:{:02}", c.hodina, c.minuta)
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
    let (w, h) = (r(1120.0).min(W - 2.0 * TV_OKRAJ_X), r(900.0).min(H - 2.0 * TV_OKRAJ_Y));
    ((W - w) / 2.0, (H - h) / 2.0, w, h)
}

/// H27: podklad okna Počasia – Domov bez počasia pod tmavou clonou, tieň a plocha okna; od stavu okna nezávisí.
/// Hostiteľ si ho môže uložiť a pri klávese v okne kresliť len [`pocasie_na_podklade`] (na RPi 400 bolo celé
/// okno pri každom klávese ~3 s). `prve_spustenie_pocasia` = toto + `pocasie_na_podklade`, bod po bode.
pub fn podklad_pocasia(d: &Domov, v: &Vzhlad, mierka: f32) -> Kreslic {
    let (t, st) = (v.tema, d.stupnica());
    let mut k = Kreslic::novy(W, H, mierka, t.okolie);
    prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None);
    let mut bez = d.clone();
    bez.zrus_pocasie();
    kresli_obsah(&mut k, &bez, v);
    k.clona(0.0, 0.0, W, H, CLONA_OBRAZU, 200);
    // Domov pod tmavou clonou nie je na čítanie – meria sa len okno
    if let Some(m) = k.merania.as_mut() {
        m.clear();
    }
    let (x, y, w, h) = okno_pocasia(st);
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
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let u = d.udaje();
    let (dx, dy) = posun_setrica(u.cas);
    let mut k = Kreslic::novy(W, H, mierka, 0x000000);
    // kvet: logo zväčšené a stlmené na 22 % (čierny bod okolo ostane čierny)
    let mut kv = Kreslic::novy(640.0, 640.0, mierka, 0x000000);
    znak::kresli(&mut kv, Znak::Orchidea, t, 0.0, 0.0, 640.0);
    let (ox, oy) = (((1180.0 + dx) * mierka) as usize, ((240.0 + dy) * mierka) as usize);
    for r in 0..kv.p.vyska {
        for c in 0..kv.p.sirka {
            let b = kv.p.body[r * kv.p.sirka + c];
            let (py, px) = (oy + r, ox + c);
            if py < k.p.vyska && px < k.p.sirka {
                k.p.body[py * k.p.sirka + px] = zmiesaj(0x000000, b, 56);
            }
        }
    }
    let hodiny = rez_hodin(st, 2.2);
    // tlmené sivé na čiernej (≥ 4,5 : 1); v téme s vysokým kontrastom farby témy (7 : 1)
    let (tlmena, tlmena2) = if t.vysoky_kontrast { (t.text, t.text_druhy) } else { (0x9A9EA6, 0x8A8E96) };
    let (x, y) = (220.0 + dx, 520.0 + dy);
    k.cisla(&cas(u.cas), x, y, hodiny, tlmena);
    k.text(&texty::datum(j, u.datum), x + 4.0, y + 40.0 + st.text.velkost, st.text, tlmena);
    if let Some(m) = riadok_menin(&k, j, &u.meniny, W - TV_OKRAJ_X - x - 4.0, st.popis) {
        k.text(&m, x + 4.0, y + 80.0 + st.text.velkost + st.popis.velkost, st.popis, tlmena2);
    }
    k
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

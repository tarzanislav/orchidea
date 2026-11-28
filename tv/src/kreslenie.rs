//! Kreslenie domovskej obrazovky TV (Domov) do plátna – obraz pre KMS (zobrazenie robí správca systému (KLÍČ)).
//!
//! Kreslí sa z modelu [`Domov`] (údaje, rozloženie a zameranie) – polohy prvkov sú tie isté ako pri pohybe
//! zamerania. Texty idú cez katalóg ([`crate::texty`]); prvky vzhľadu z `vzhlad::prvky_tv`. Pozadie je statické –
//! systém ho môže uložiť a pri zmene zamerania prekresliť len oblasť z [`crate::Akcia::Prekresli`].
//!
//! **Bežná a menšia veľkosť písma** (mierka stupnice do 1,2). Pri väčšom písme bude usporiadanie po radoch (návrh
//! `domov_2_najvacsie_pismo.png`) – model zamerania preň sa ešte doplní.

use crate::domov::{
    Domov, IKONA_APLIKACIE, POLOZKY_SYSTEMU, PrvokDomova, bunka_aplikacie, panely, polozka_systemu,
    polozka_zdroja, tlacidlo_vypnut,
};
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk, Text};
use crate::udalosti::{Cas, DruhZdroja, Pocasie};
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R, R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, Obrazok, PozadieDomova, StavPocasia, rez_hodin, zameranie};
use orchidea_vzhlad::tema::{CLONA_OBRAZU, Tema};
use orchidea_vzhlad::znak::{self, Znak};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Ako kresliť: téma (na Domove TV len tmavé), stupnica TV, pozadie, jazyk prostredia.
#[derive(Debug, Clone, Copy)]
pub struct Vzhlad<'a> {
    pub tema: &'a Tema,
    pub stupnica: StupnicaTv,
    pub pozadie: PozadieDomova,
    pub jazyk: Jazyk,
}

fn nahlad(d: &Domov, i: usize) -> Option<Obrazok<'_>> {
    d.udaje().pokracovanie.get(i)?.nahlad.as_ref().map(|(body, w, h)| Obrazok { body, w: *w, h: *h })
}

/// Domovská obrazovka TV v mierke `mierka` (1 = 1920 × 1080, 2 = 4K).
pub fn domov(d: &Domov, v: &Vzhlad, mierka: f32) -> Kreslic {
    let mut k = Kreslic::novy(W, H, mierka, v.tema.okolie);
    // pozadie 2: atmosféra zameraného filmu (alebo prvého v rade, keď zameranie nie je na karte)
    let film = match d.zamerany() {
        PrvokDomova::Pokracovat(i) => i,
        _ => 0,
    };
    prvky_tv::pozadie_domova(&mut k, v.tema, v.pozadie, nahlad(d, film));
    kresli_mozaiku(&mut k, d, v);
    k
}

fn kresli_mozaiku(k: &mut Kreslic, d: &Domov, v: &Vzhlad) {
    let (t, st, j) = (v.tema, &v.stupnica, v.jazyk);
    let u = d.udaje();
    let [ap, dn, po, pk, zd, sy] = panely();
    let zamerany = d.zamerany();
    // Aplikácie
    prvky_tv::panel(k, t, ap.x, ap.y, ap.w, ap.h, Some(texty::text(j, Text::Aplikacie)), st.text);
    for (i, (p, o)) in d.prvky().iter().filter(|(p, _)| matches!(p, PrvokDomova::Aplikacia(_))).enumerate() {
        let PrvokDomova::Aplikacia(a) = p else { continue };
        let (_, bunka) = bunka_aplikacie(i);
        let popis = texty::aplikacia(j, *a);
        prvky_tv::aplikacia(k, t, *a, popis, o.x, o.y, o.w, bunka, st.popis, *p == zamerany, None);
    }
    if let Some((_, o)) = d.prvky().iter().find(|(p, _)| *p == PrvokDomova::PridatModul) {
        pridat_modul(k, t, st, j, *o, zamerany == PrvokDomova::PridatModul);
    }
    // Dnes
    prvky_tv::panel(k, t, dn.x, dn.y, dn.w, dn.h, None, st.text);
    znak::kresli(k, Znak::Orchidea, t, dn.x + dn.w - 32.0 - 48.0, dn.y + 32.0, 48.0);
    let hodiny = rez_hodin(st, 1.4);
    k.cisla(&cas(u.cas), dn.x + 32.0, dn.y + 32.0 + hodiny.velkost, hodiny, t.text);
    let datum = texty::datum(j, u.datum);
    k.text(&datum, dn.x + 32.0, dn.y + 32.0 + hodiny.velkost + 24.0 + st.text.velkost, st.text, t.text);
    if let Some(m) = texty::meniny(j, &u.meniny) {
        k.text(&m, dn.x + 32.0, dn.y + dn.h - 28.0, st.popis, t.text_druhy);
    }
    // Počasie
    prvky_tv::panel(k, t, po.x, po.y, po.w, po.h, None, st.text);
    pocasie(k, t, st, j, u.pocasie.as_ref(), po);
    if zamerany == PrvokDomova::Pocasie {
        zameranie(k, t, po.x, po.y, po.w, po.h, 24.0);
    }
    // Pokračovať
    prvky_tv::panel(k, t, pk.x, pk.y, pk.w, pk.h, Some(texty::text(j, Text::PokracovatVPozerani)), st.text);
    for (p, o) in d.prvky() {
        if let PrvokDomova::Pokracovat(i) = p {
            let f = &u.pokracovanie[*i];
            let rez = if *i == 0 { st.text } else { st.popis };
            let z = *p == zamerany;
            prvky_tv::karta(k, t, nahlad(d, *i), &f.nazov, f.postup, o.x, o.y, o.w, o.h, rez, z);
        }
    }
    // Zdroje – nepripojené tlmene (nedajú sa zamerať)
    prvky_tv::panel(k, t, zd.x, zd.y, zd.w, zd.h, Some(texty::text(j, Text::Zdroje)), st.text);
    for (i, dz) in DruhZdroja::VSETKY.iter().enumerate() {
        let o = polozka_zdroja(i);
        let pripojeny = u.zdroje.iter().any(|(z, p)| z == dz && *p);
        let z = zamerany == PrvokDomova::Zdroj(*dz);
        let popis = texty::aplikacia(j, dz.ikona());
        prvky_tv::polozka_vedla(k, t, dz.ikona(), popis, o.x, o.y, o.h, st.popis, z, !pripojeny);
    }
    // Systém; Vypnúť vpravo hore, obsah zarovnaný vpravo
    prvky_tv::panel(k, t, sy.x, sy.y, sy.w, sy.h, Some(texty::text(j, Text::System)), st.text);
    for (i, a) in POLOZKY_SYSTEMU.iter().enumerate() {
        let o = polozka_systemu(i);
        let z = zamerany == PrvokDomova::System(*a);
        prvky_tv::polozka_vedla(k, t, *a, texty::aplikacia(j, *a), o.x, o.y, o.h, st.popis, z, false);
    }
    let o = tlacidlo_vypnut();
    let popis = texty::aplikacia(j, Aplikacia::Vypnut);
    let x = o.x + o.w - (o.h + 14.0 + k.sirka(popis, st.popis));
    let z = zamerany == PrvokDomova::System(Aplikacia::Vypnut);
    prvky_tv::polozka_vedla(k, t, Aplikacia::Vypnut, popis, x, o.y, o.h, st.popis, z, false);
}

/// Miesto na ďalší modul (prerušovaný rámik s plusom).
fn pridat_modul(k: &mut Kreslic, t: &Tema, st: &StupnicaTv, j: Jazyk, o: Obdlznik, z: bool) {
    let (x, y, s, okraj) = (o.x, o.y, IKONA_APLIKACIE, 8.0);
    k.ram_dnu(x + okraj, y + okraj, s - 2.0 * okraj, s - 2.0 * okraj, s * 0.22, 3.0, t.okraj_silny);
    k.ikona(Ikona::Plus, x + s / 2.0 - 24.0, y + s / 2.0 - 24.0, 48.0, if z { t.text } else { t.text_druhy });
    if z {
        zameranie(k, t, x, y, s, s, s * 0.24);
    }
    let popis = texty::text(j, Text::PridatModul);
    let (_, bunka) = bunka_aplikacie(7);
    for (i, r) in prvky_tv::dva_riadky(k, popis, bunka - 8.0, st.popis).iter().enumerate() {
        let sw = k.sirka(r, st.popis);
        let zakladna =
            y + s + st.popis.velkost + if z { 28.0 } else { 20.0 } + i as f32 * (st.popis.velkost + 12.0);
        k.text(r, x + (s - sw) / 2.0, zakladna, st.popis, if z { t.text } else { t.text_druhy });
    }
}

/// Panel Počasie: teraz + 3 dni a zdroj, alebo výzva na zadanie miesta (nič sa neposiela).
fn pocasie(k: &mut Kreslic, t: &Tema, st: &StupnicaTv, j: Jazyk, p: Option<&Pocasie>, po: Obdlznik) {
    let Some(p) = p else {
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
            texty::text(j, Text::Pocasie),
            po.x + 128.0,
            po.y + 24.0 + st.nadpis.velkost,
            st.nadpis,
            t.text,
        );
        let y = po.y + 24.0 + st.nadpis.velkost + 40.0;
        k.text(texty::text(j, Text::PocasieNastavit), po.x + 128.0, y, st.popis, t.text_druhy);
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
    k.text(texty::text(j, Text::ZdrojPocasiaKratko), po.x + 32.0, po.y + po.h - 28.0, st.popis, t.text_druhy);
}

/// Čas „20:45“ (24-hodinový vo všetkých jazykoch).
fn cas(c: Cas) -> String {
    format!("{:02}:{:02}", c.hodina, c.minuta)
}

/// Prvé spustenie Počasia: Domov bez počasia pod tmavou clonou a okno s textom o súkromí a výberom kraj → obec
/// z miestneho zoznamu (pri výbere sa nič neposiela). `kraj` – vybraný kraj, `obec` – zameraná obec.
pub fn prve_spustenie_pocasia(
    d: &Domov,
    v: &Vzhlad,
    mierka: f32,
    kraje: &[&str],
    obce: &[&str],
    kraj: usize,
    obec: usize,
) -> Kreslic {
    let (t, st, j) = (v.tema, &v.stupnica, v.jazyk);
    let mut k = Kreslic::novy(W, H, mierka, t.okolie);
    prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None);
    let mut bez = d.clone();
    bez.zrus_pocasie();
    kresli_mozaiku(&mut k, &bez, v);
    k.clona(0.0, 0.0, W, H, CLONA_OBRAZU, 200);
    let (w, h) = (1120.0, 900.0);
    let (x, y) = ((W - w) / 2.0, 90.0);
    k.tien(x, y, w, h, R_VELKE, 32.0, t.tien.max(6));
    k.obdlznik(x, y, w, h, R_VELKE, t.plocha_vyssia);
    prvky_tv::pocasie(&mut k, StavPocasia::Polojasno, x + 48.0, y + 28.0, 88.0, t.text, t.hviezda);
    k.text(texty::text(j, Text::Pocasie), x + 160.0, y + 72.0 + st.nadpis.velkost / 2.0, st.nadpis, t.text);
    let mut ty = y + 176.0;
    for r in prvky_tv::zalom(&k, texty::text(j, Text::PocasieSukromie), w - 112.0, st.popis) {
        k.text(&r, x + 56.0, ty, st.popis, t.text);
        ty += st.popis.velkost + 18.0;
    }
    // výber kraj → obec (ovládačom pohodlnejší ako písanie)
    let (lx, lw) = (x + 56.0, 440.0);
    let (ox, ow) = (lx + lw + 32.0, w - 112.0 - lw - 32.0);
    let hy = ty + 12.0;
    k.text(texty::text(j, Text::Kraj), lx, hy, st.popis, t.text_druhy);
    k.text(texty::text(j, Text::Obec), ox, hy, st.popis, t.text_druhy);
    let rh = 52.0;
    let riadkov = ((y + h - 56.0 - 72.0 - 24.0 - 56.0 - hy - 20.0) / rh).floor().max(1.0) as usize;
    for i in 0..riadkov.min(kraje.len().max(obce.len())) {
        let ry = hy + 20.0 + i as f32 * rh;
        if i == kraj {
            // vybraný kraj – neutrálne; zameraná obec – akcent a rámik (akcent = zameranie)
            k.obdlznik(lx, ry, lw, rh - 8.0, R, t.prvok_pod_mysou);
        }
        if i == obec {
            k.obdlznik(ox, ry, ow, rh - 8.0, R, t.akcent);
            zameranie(&mut k, t, ox, ry, ow, rh - 8.0, R);
        }
        if let Some(kr) = kraje.get(i) {
            k.text(kr, lx + 20.0, zakladna_v_strede(ry, rh - 8.0, st.popis), st.popis, t.text);
        }
        if let Some(ob) = obce.get(i) {
            let f = if i == obec { t.akcent_text } else { t.text };
            k.text(ob, ox + 20.0, zakladna_v_strede(ry, rh - 8.0, st.popis), st.popis, f);
        }
    }
    let zdroj_y = y + h - 56.0 - 72.0 - 24.0;
    k.text(texty::text(j, Text::ZdrojPocasia), x + 56.0, zdroj_y, st.popis, t.text_druhy);
    // tlačidlá – neutrálne (zameranie je v zozname obcí)
    let by = y + h - 56.0 - 72.0;
    let mut bx = x + 56.0;
    for s in [Text::ZadatMiesto, Text::BezPocasia] {
        let s = texty::text(j, s);
        let bw = k.sirka(s, st.text) + 80.0;
        k.obdlznik(bx, by, bw, 72.0, R_VELKE, t.prvok_pod_mysou);
        k.text(s, bx + 40.0, zakladna_v_strede(by, 72.0, st.text), st.text, t.text);
        bx += bw + 32.0;
    }
    k
}

/// Posun šetriča proti vypáleniu OLED: 9 polôh v mriežke ±8 bodov, mení sa každú minútu.
pub fn posun_setrica(c: Cas) -> (f32, f32) {
    let i = (c.hodina as u32 * 60 + c.minuta as u32) % 9;
    ((i % 3) as f32 * 8.0 - 8.0, (i / 3) as f32 * 8.0 - 8.0)
}

/// Šetrič obrazovky „Nočná orchidea“ – čierna plocha (OLED nesvieti), veľký tlmený kvet, hodiny, dátum a meniny.
/// Prekreslí sa raz za minútu s posunom [`posun_setrica`]; po 30 min TV do pohotovosti cez CEC (KLÍČ).
pub fn setric(d: &Domov, v: &Vzhlad, mierka: f32) -> Kreslic {
    let (t, st, j) = (v.tema, &v.stupnica, v.jazyk);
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
    if let Some(m) = texty::meniny(j, &u.meniny) {
        k.text(&m, x + 4.0, y + 80.0 + st.text.velkost + st.popis.velkost, st.popis, tlmena2);
    }
    k
}

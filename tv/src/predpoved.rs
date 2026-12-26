//! **Predpoveď počasia** (fronta C bod 5; posudok Fable 25. 12.: „OK na počasí má ukázať predpoveď, zmena miesta
//! až vnútri“). OK na Počasí na Domove (so zadanou obcou a údajmi) otvorí okno nad Domovom pod clonou:
//!
//! - **teraz** – veľká ikona, teplota, popis podľa kódu WMO, pocitová teplota, vietor, zrážky, východ a západ slnka,
//! - **najbližšie hodiny** – od aktuálnej hodiny (údaje H238, najviac 12 stĺpcov – koľko sa zmestí),
//! - **ďalšie dni** – deň, ikona, najvyššia a najnižšia teplota (údaje H383, 7 dní),
//! - tlačidlo **Zmeniť obec** (OK) – výber miesta ([`crate::pocasie::OknoPocasia`]); Späť okno zavrie.
//!
//! Okno má vzhľad karty Počasia z Domova (H383 – hlboká modrá „Nočná orchidea“, svetlé témy perlová karta, vysoký
//! kontrast panel témy). Kreslí sa len pri otvorení a pri nových údajoch (v okne nie je pohyb – chladný systém).
//! Nič sa neposiela: údaje sú tie, ktoré Domov už má.

use crate::domov::Domov;
use crate::ikony_pocasia;
use crate::kreslenie::{self, Vzhlad};
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::texty;
use crate::udalosti::{Kluc, Pocasie};
use orchidea_pismo::{DOLE, HORE};
use orchidea_vzhlad::ikony_pocasia::IkonaPocasia;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv;
use orchidea_vzhlad::tema::CLONA_OBRAZU;

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Najviac stĺpcov najbližších hodín.
pub const NAJVIAC_HODIN: usize = 12;

/// Texty okna predpovede (cs/sk/en).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("predpoved.hodiny", "Nejbližší hodiny", "Najbližšie hodiny", "Next hours"),
    ("predpoved.dni", "Další dny", "Ďalšie dni", "Next days"),
    ("predpoved.zmenit_obec", "Změnit obec", "Zmeniť obec", "Change place"),
    ("predpoved.vychod_zapad", "slunce {v} – {z}", "slnko {v} – {z}", "sun {v} – {z}"),
    ("predpoved.teraz", "teď", "teraz", "now"),
];

/// Výsledok klávesu v okne predpovede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkciaPredpovede {
    Nic,
    /// Späť (alebo Domov) – zavrieť okno, Domov späť
    Zavriet,
    /// OK na Zmeniť obec – hostiteľ otvorí výber miesta ([`crate::pocasie::OknoPocasia`])
    ZmenitObec,
}

/// Okno predpovede (jediný prvok – tlačidlo Zmeniť obec, stále zamerané).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OknoPredpovede;

impl OknoPredpovede {
    pub fn nove() -> OknoPredpovede {
        OknoPredpovede
    }

    /// Kláves ovládača: OK = Zmeniť obec, Späť a Domov = zavrieť; ostatné nič (bez prekreslenia).
    pub fn kluc(&mut self, k: Kluc) -> AkciaPredpovede {
        match k {
            Kluc::Ok => AkciaPredpovede::ZmenitObec,
            Kluc::Spat | Kluc::Domov => AkciaPredpovede::Zavriet,
            _ => AkciaPredpovede::Nic,
        }
    }

    /// Riadok nápovedy okna (vpravo v riadku nadpisu).
    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        vec![(Tlacidlo::Ok, "napoveda.zmenit_obec"), (Tlacidlo::Spat, "napoveda.zavriet")]
    }
}

/// Má Domov údaje na predpoveď? (Inak OK na Počasí otvorí výber miesta ako doteraz.)
pub fn ma_udaje(d: &Domov) -> bool {
    d.udaje().pocasie.udaje().is_some()
}

/// Rozmer okna predpovede (body): celá výška bezpečnej plochy grafiky, šírka podľa stupnice.
pub fn oblast(st: &StupnicaTv) -> Obdlznik {
    let r = |b: f32| st.rozmer(b);
    let w = r(1600.0).min(W - 2.0 * st.okraj_x());
    let h = H - 2.0 * st.okraj_y();
    Obdlznik::novy(((W - w) / 2.0).round(), ((H - h) / 2.0).round(), w, h)
}

/// Najbližšie hodiny od aktuálnej (vrátane) – najviac `n`.
pub fn najblizsie_hodiny(d: &Domov, p: &Pocasie, n: usize) -> Vec<crate::udalosti::HodinaPredpovede> {
    let u = d.udaje();
    let teraz = ((u.datum.rok, u.datum.mesiac, u.datum.den), u.cas.hodina);
    p.hodiny.iter().filter(|h| (h.datum, h.hodina) >= teraz).take(n).copied().collect()
}

/// Minúty od polnoci z „07:43“.
fn minuty(t: &str) -> Option<u16> {
    let (h, m) = t.split_once(':')?;
    Some(h.trim().parse::<u16>().ok()? * 60 + m.trim().parse::<u16>().ok()?)
}

/// Je hodina `hodina` (stred hodiny) medzi východom a západom slnka? Bez časov východu a západu deň 7–17 h.
fn je_den(p: &Pocasie, hodina: u8) -> bool {
    let stred = u16::from(hodina) * 60 + 30;
    match (p.vychod.as_deref().and_then(minuty), p.zapad.as_deref().and_then(minuty)) {
        (Some(v), Some(z)) => stred >= v && stred < z,
        _ => (7..17).contains(&hodina),
    }
}

/// Nakreslí Domov pod tmavou clonou a okno predpovede (len pri otvorení a pri nových údajoch).
pub fn kresli(d: &Domov, v: &Vzhlad, mierka: f32, okno: &OknoPredpovede) -> Kreslic {
    let mut k = kreslenie::domov(d, v, mierka);
    k.clona(0.0, 0.0, W, H, CLONA_OBRAZU, 200);
    // Domov pod tmavou clonou nie je na čítanie – meria sa len okno
    if let Some(m) = k.merania.as_mut() {
        m.clear();
    }
    kresli_okno(&mut k, d, v, okno);
    k
}

/// Okno predpovede na hotovom obraze `k` (Domov pod clonou).
pub fn kresli_okno(k: &mut Kreslic, d: &Domov, v: &Vzhlad, okno: &OknoPredpovede) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let r = |b: f32| st.rozmer(b);
    let o = oblast(st);
    let fk = kreslenie::farby_karty_pocasia(t);
    k.tien(o.x, o.y, o.w, o.h, R_VELKE, 32.0, t.tien.max(6));
    kreslenie::karta_pocasia(k, t, o, st.popis);
    let p = r(48.0);
    let (x0, x1) = (o.x + p, o.x + o.w - p);
    let Some(pocasie) = d.udaje().pocasie.udaje() else { return };
    // nadpis – obec; vpravo riadok nápovedy
    let zn = o.y + p + HORE * st.nadpis.velkost;
    let obec = prvky_tv::skrat_na(k, &pocasie.obec, (x1 - x0) * 0.6, st.nadpis);
    k.text(&obec, x0, zn, st.nadpis, fk.akcent);
    let x_nap = x0 + k.sirka(&obec, st.nadpis) + r(48.0);
    napoveda::kresli_pri_nadpise(k, v, st, x_nap, x1, zn, st.nadpis, &okno.riadok_napovedy());
    // dole: tlačidlo Zmeniť obec (stále zamerané), vedľa neho vpravo zdroj údajov (pod ním, keď sa nezmestí)
    let bh = r(72.0).max((HORE - DOLE) * st.text.velkost + r(16.0));
    let tl = texty::text(j, "predpoved.zmenit_obec");
    let bw = (k.sirka(tl, st.text) + r(80.0)).min(x1 - x0);
    let zdroj = texty::text(j, "pocasie.zdroj_kratko");
    let vedla = bw + r(32.0) + k.sirka(zdroj, st.popis) <= x1 - x0;
    let riadok_p = (HORE - DOLE) * st.popis.velkost;
    let by = if vedla { o.y + o.h - p - bh } else { o.y + o.h - p - riadok_p - r(12.0) - bh };
    k.obdlznik(x0, by, bw, bh, R_VELKE, t.akcent);
    let tl = prvky_tv::skrat_na(k, tl, bw - r(48.0), st.text);
    k.text(&tl, x0 + r(40.0), zakladna_v_strede(by, bh, st.text), st.text, t.akcent_text);
    prvky_tv::zameranie(k, t, x0, by, bw, bh, R_VELKE);
    if vedla {
        k.text_vpravo(zdroj, x1, zakladna_v_strede(by, bh, st.popis), st.popis, fk.text_druhy);
    } else {
        let zdroj = prvky_tv::skrat_na(k, zdroj, x1 - x0, st.popis);
        k.text(&zdroj, x0, o.y + o.h - p + DOLE * st.popis.velkost, st.popis, fk.text_druhy);
    }
    // obsah medzi nadpisom a tlačidlom
    let hore = zn - DOLE * st.nadpis.velkost + r(24.0);
    let dole = by - r(24.0);
    kresli_obsah(k, d, v, pocasie, Obdlznik::novy(x0, hore, x1 - x0, dole - hore));
}

/// Výška bloku „teraz“ pri ikone `ik_teraz` (ikona, teplota a popis; údaje vpravo, ktoré sa vedľa nich nezmestia,
/// vypadnú od konca).
fn vyska_teraz(st: &StupnicaTv, ik_teraz: f32) -> f32 {
    let r = |b: f32| st.rozmer(b);
    let rt = kreslenie::rez_teploty_dnes(st);
    let teplota_a_popis = (HORE - DOLE) * rt.velkost + r(8.0) + (HORE - DOLE) * st.text.velkost;
    ik_teraz.max(teplota_a_popis)
}

/// Výška pásu stĺpcov pri ikone `ik`: nadpis pásu (ak `s_nadpisom`), čas/deň, ikona a `riadkov` riadkov teplôt.
fn vyska_pasu(st: &StupnicaTv, ik: f32, riadkov: usize, s_nadpisom: bool) -> f32 {
    let r = |b: f32| st.rozmer(b);
    let riadok = (HORE - DOLE) * st.popis.velkost;
    let nadpis = if s_nadpisom { riadok + r(8.0) } else { 0.0 };
    nadpis + riadok + r(4.0) + ik + r(4.0) + riadkov as f32 * riadok
}

/// Rozloženie obsahu: ikona teraz, ikona stĺpcov, s hodinami, s nadpismi pásov, s najnižšou teplotou dní.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Volba {
    ik_teraz: f32,
    ik: f32,
    hodiny: bool,
    nadpisy: bool,
    min: bool,
}

/// Teraz, najbližšie hodiny a ďalšie dni v obdĺžniku `o` – pri väčšom písme menšie ikony, potom bez hodín, potom
/// bez nadpisov pásov, nakoniec dni len s najvyššou teplotou (dni ostanú vždy).
fn kresli_obsah(k: &mut Kreslic, d: &Domov, v: &Vzhlad, p: &Pocasie, o: Obdlznik) {
    let (t, st, j) = (v.tema, d.stupnica(), v.jazyk);
    let r = |b: f32| st.rozmer(b);
    let fk = kreslenie::farby_karty_pocasia(t);
    let medzera = r(24.0);
    let udaje = udaje_teraz(p, j);
    let ikony = [
        (r(150.0), r(72.0)),
        (r(120.0), r(60.0)),
        (r(96.0), r(52.0)),
        (r(80.0), r(44.0)),
        (r(64.0), r(36.0)),
    ];
    let vyska = |v: Volba| {
        let teraz = vyska_teraz(st, v.ik_teraz);
        let hodiny = if v.hodiny { medzera + vyska_pasu(st, v.ik, 1, v.nadpisy) } else { 0.0 };
        teraz + hodiny + medzera + vyska_pasu(st, v.ik, if v.min { 2 } else { 1 }, v.nadpisy)
    };
    let kandidati = [(true, true, true), (false, true, true), (false, false, true), (false, false, false)]
        .into_iter()
        .flat_map(|(hodiny, nadpisy, min)| {
            ikony.iter().map(move |&(ik_teraz, ik)| Volba { ik_teraz, ik, hodiny, nadpisy, min })
        });
    let mut posledna =
        Volba { ik_teraz: ikony[4].0, ik: ikony[4].1, hodiny: false, nadpisy: false, min: false };
    let mut volba = None;
    for v in kandidati {
        posledna = v;
        if vyska(v) <= o.h + 0.5 {
            volba = Some(v);
            break;
        }
    }
    let Volba { ik_teraz, ik, hodiny: s_hodinami, nadpisy, min: s_min } = volba.unwrap_or(posledna);
    let teraz_h = vyska_teraz(st, ik_teraz);
    // --- teraz
    let ikona = ikony_pocasia::ikona(p.kod, p.stav, p.je_den);
    ikony_pocasia::kresli(k, t, ikona, o.x, o.y, ik_teraz);
    let tx = o.x + ik_teraz + r(28.0);
    let rt = kreslenie::rez_teploty_dnes(st);
    let zt = o.y + HORE * rt.velkost;
    let x_teplota = k.cisla(&texty::teplota(p.teplota_c), tx, zt, rt, fk.text);
    let popis = match texty::popis_ikony(j, ikona) {
        "" => texty::stav_pocasia(j, p.stav),
        s => s,
    };
    let zp = zt - DOLE * rt.velkost + HORE * st.text.velkost + r(8.0);
    let w_stlpca = (o.x + o.w - tx) * 0.5;
    k.text(&prvky_tv::skrat_na(k, popis, w_stlpca.max(x_teplota - tx), st.text), tx, zp, st.text, fk.text);
    // vpravo údaje pod sebou (pocitová, vietor, zrážky, slnko)
    let ux = (tx + w_stlpca).max(x_teplota + r(48.0));
    let riadok_p = (HORE - DOLE) * st.popis.velkost + r(4.0);
    let mut uz = o.y + HORE * st.popis.velkost;
    for u in udaje {
        if uz - DOLE * st.popis.velkost > o.y + teraz_h + 0.5 || ux >= o.x + o.w {
            break;
        }
        k.text(&prvky_tv::skrat_na(k, &u, o.x + o.w - ux, st.popis), ux, uz, st.popis, fk.text_druhy);
        uz += riadok_p;
    }
    let mut y = o.y + teraz_h + medzera;
    // --- najbližšie hodiny
    if s_hodinami {
        let hodiny = najblizsie_hodiny(d, p, NAJVIAC_HODIN);
        let w_st = stlpec(k, st, ik, &["00:00", &texty::teplota(-20)]);
        let n = (((o.w + r(16.0)) / w_st).floor() as usize).clamp(1, NAJVIAC_HODIN).min(hodiny.len());
        let stlpce: Vec<(String, IkonaPocasia, String)> = hodiny
            .iter()
            .take(n)
            .enumerate()
            .map(|(i, h)| {
                let cas = if i == 0 {
                    texty::text(j, "predpoved.teraz").to_string()
                } else {
                    orchidea_lokalizacia::datum::cas(h.hodina, 0)
                };
                let ikona = ikony_pocasia::ikona(None, h.stav, Some(je_den(p, h.hodina)));
                (cas, ikona, texty::teplota(h.teplota_c))
            })
            .collect();
        let h = vyska_pasu(st, ik, 1, nadpisy);
        let nadpis = nadpisy.then(|| texty::text(j, "predpoved.hodiny"));
        pas(k, v, st, Obdlznik::novy(o.x, y, o.w, h), nadpis, ik, &stlpce, &[]);
        y += h + medzera;
    }
    // --- ďalšie dni
    let dni: Vec<(String, IkonaPocasia, String)> = p
        .predpoved
        .iter()
        .map(|den| {
            let ikona = ikony_pocasia::ikona(den.kod, den.stav, Some(true));
            (texty::den_kratko(j, den.den_v_tyzdni).to_string(), ikona, texty::teplota(den.max_c))
        })
        .collect();
    let min: Vec<String> = p.predpoved.iter().map(|den| texty::teplota(den.min_c)).collect();
    let h = vyska_pasu(st, ik, if s_min { 2 } else { 1 }, nadpisy);
    let nadpis = nadpisy.then(|| texty::text(j, "predpoved.dni"));
    let min = if s_min { min } else { Vec::new() };
    pas(k, v, st, Obdlznik::novy(o.x, y, o.w, h), nadpis, ik, &dni, &min);
}

/// Údaje vpravo od teploty teraz (pocitová, vietor, zrážky, východ a západ slnka) – tie, ktoré služba poslala.
fn udaje_teraz(p: &Pocasie, j: texty::Jazyk) -> Vec<String> {
    let mut udaje: Vec<String> = Vec::new();
    if let Some(c) = p.pocitova_c {
        udaje.push(texty::text_s(j, "pocasie.pocitovo", &[("t", &texty::teplota(c))]));
    }
    if let Some(vietor) = p.vietor_kmh {
        udaje.push(texty::text_s(j, "pocasie.vietor", &[("v", &vietor.to_string())]));
    }
    if let Some(mm) = p.zrazky_mm {
        let mm = orchidea_lokalizacia::cislo(f64::from(mm), 1, j);
        udaje.push(texty::text_s(j, "pocasie.zrazky", &[("mm", &mm)]));
    }
    if let (Some(vy), Some(za)) = (&p.vychod, &p.zapad) {
        udaje.push(texty::text_s(j, "predpoved.vychod_zapad", &[("v", vy), ("z", za)]));
    }
    udaje
}

/// Šírka stĺpca pásu: ikona alebo najširší z textov `vzory` a medzera.
fn stlpec(k: &Kreslic, st: &StupnicaTv, ik: f32, vzory: &[&str]) -> f32 {
    let w = vzory.iter().map(|t| k.sirka(t, st.popis)).fold(ik, f32::max);
    w + st.rozmer(28.0)
}

/// Pás stĺpcov (hodiny alebo dni): nadpis pásu, potom v stĺpcoch čas/deň, ikona a teplota (pri dňoch pod ňou
/// najnižšia). Stĺpce, ktoré sa nezmestia, vypadnú od konca.
#[allow(clippy::too_many_arguments)]
fn pas(
    k: &mut Kreslic,
    v: &Vzhlad,
    st: &StupnicaTv,
    o: Obdlznik,
    nadpis: Option<&str>,
    ik: f32,
    stlpce: &[(String, IkonaPocasia, String)],
    pod: &[String],
) {
    let t = v.tema;
    let r = |b: f32| st.rozmer(b);
    let fk = kreslenie::farby_karty_pocasia(t);
    let riadok = (HORE - DOLE) * st.popis.velkost;
    let mut y = o.y;
    if let Some(n) = nadpis {
        k.text(
            &prvky_tv::skrat_na(k, n, o.w, st.popis),
            o.x,
            y + HORE * st.popis.velkost,
            st.popis,
            fk.text_druhy,
        );
        y += riadok + r(8.0);
    }
    let mut vzory: Vec<&str> = Vec::new();
    for (a, _, b) in stlpce {
        vzory.push(a);
        vzory.push(b);
    }
    vzory.extend(pod.iter().map(|s| s.as_str()));
    let w_min = stlpec(k, st, ik, &vzory);
    let n = (((o.w + r(28.0)) / w_min).floor() as usize).min(stlpce.len());
    // stĺpce rozložené po šírke okna (najviac dvojnásobok najužšieho – pri málo stĺpcoch nie sú roztiahnuté)
    let w_st = if n == 0 { w_min } else { ((o.w + r(28.0)) / n as f32).min(2.0 * w_min).floor() };
    let y_cas = y + HORE * st.popis.velkost;
    let y_ik = y_cas - DOLE * st.popis.velkost + r(4.0);
    let y_t = y_ik + ik + r(4.0) + HORE * st.popis.velkost;
    for (i, (hore, ikona, teplota)) in stlpce.iter().take(n).enumerate() {
        let x = o.x + i as f32 * w_st;
        let wt = w_st - r(28.0);
        k.text_v_strede(hore, x, wt, y_cas, st.popis, fk.text_druhy);
        ikony_pocasia::kresli(k, t, *ikona, x + (wt - ik) / 2.0, y_ik, ik);
        let tw = k.sirka_cisel(teplota, st.popis);
        k.cisla(teplota, x + (wt - tw) / 2.0, y_t, st.popis, fk.text);
        if let Some(m) = pod.get(i) {
            let mw = k.sirka_cisel(m, st.popis);
            k.cisla(m, x + (wt - mw) / 2.0, y_t + riadok, st.popis, fk.text_druhy);
        }
    }
}

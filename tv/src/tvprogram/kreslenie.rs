//! **Kreslenie TV programu** (H473) – vzhľad podľa podkladov Večernice (`tokeny.json`, `rozlozenie.json`, obrázky
//! zobrazení): hlavička s kartami zobrazení, riadok dní, obsah zobrazenia, lišta označených, detail relácie.
//! Stavy prvkov (`rozlozenie.json` → `stavy`): **zameraný** rám 4 body farbou akcent 2 body od prvku (v Prehľade
//! dnu), **označený** rám 3 body dnu farbou textu a fajka v krúžku vpravo hore (v úzkom políčku bodka), **práve
//! beží** pásik priebehu 4 body (v Prehľade čiara teraz cez riadky), **skončená** priehľadnosť 0,78, **zvolené**
//! tlačidlo plocha `zvolene`. Žiadny stav nestojí len na farbe. Písmo je STONKA ORCHIDEE.

use orchidea_tvprogram::{Druh, Plocha, Relacia, Zobrazenie};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::Rez;

use super::obrazovka::{Ciel, DruhPrvku, H, ObrazovkaTvProgramu, Ozdoba, Prvok, Rozvrh};
use super::rozlozenie::{self as rz, plna, rez, v, zakladna};
use super::tokeny::{FarbaA, Farby, FarbyDruhu};
use crate::kreslenie::Vzhlad;
use crate::s3::detail::skrat;

/// Váha relácie v programe: 3 výrazná, 2 bežná, 1 tichá, 0 drobná (vlastné pravidlo podľa voľby „Čo má
/// vyniknúť“; vzor `vahy.json` Večernice zatiaľ neoverený).
pub fn vaha(r: &Relacia, vyniknut: &str) -> u8 {
    let min = r.minuty();
    if min < 12.0 {
        return 0;
    }
    let hlavne = match vyniknut {
        "spravy" => matches!(r.druh, Druh::Spravy | Druh::Dokument),
        "sport" => r.druh == Druh::Sport,
        "vsetko" => return 2,
        _ => matches!(r.druh, Druh::Film | Druh::Serial),
    };
    match (hlavne, min >= 60.0) {
        (true, true) => 3,
        (true, false) => 2,
        (false, _) if matches!(r.druh, Druh::Spravy | Druh::Zabava) || min < 25.0 => 1,
        _ => 2,
    }
}

/// Dĺžka „1 h 50 min“.
pub fn dlzka(min: i64) -> String {
    match (min / 60, min % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Údaje relácie: druh · žáner · rok · séria a časť.
pub fn udaje(r: &Relacia) -> String {
    let mut v: Vec<String> = vec![r.druh.nazov().to_lowercase()];
    if let Some(z) = r.zanre.first() {
        v.push(z.clone());
    }
    match (r.seria, r.cast) {
        (Some(s), Some(c)) => v.push(format!("{s}. séria, {c}. časť")),
        (None, Some(c)) => v.push(format!("{c}. časť")),
        _ => {}
    }
    if let Some(rok) = r.rok {
        v.push(rok.to_string());
    }
    v.join(" · ")
}

struct Pero<'a> {
    k: Kreslic,
    f: &'a Farby,
    m: f32,
    noc: bool,
}

impl Pero<'_> {
    fn c(&self, x: FarbaA) -> u32 {
        plna(x, self.f.pozadie.0)
    }

    fn rez(&self, velkost: f32, hrubka: f32) -> Rez {
        rez(velkost, hrubka, self.m)
    }

    fn text(&mut self, t: &str, x: f32, y: f32, w: f32, r: Rez, farba: u32) {
        if w <= 4.0 || t.is_empty() {
            return;
        }
        let t = skrat(&self.k, t, w, r);
        self.k.text(&t, x, y, r, farba);
    }

    fn zamerany(&mut self, p: Plocha, polomer: f32, dnu: bool) {
        let (hrubka, medzera) = (4.0 * self.m, 2.0 * self.m);
        let o = if dnu { -hrubka / 2.0 } else { medzera + hrubka / 2.0 };
        let akcent = self.c(self.f.akcent);
        self.k.ram(p.x - o, p.y - o, p.w + 2.0 * o, p.h + 2.0 * o, (polomer + o).max(0.0), hrubka, akcent);
    }

    fn oznaceny(&mut self, p: Plocha, polomer: f32) {
        let m = self.m;
        let text = self.c(self.f.text);
        let pozadie = self.c(self.f.pozadie);
        self.k.ram_dnu(p.x, p.y, p.w, p.h, polomer, 3.0 * m, text);
        if p.w < 52.0 * m {
            self.k.kruh(p.x + p.w - 8.0 * m, p.y + p.h - 8.0 * m, 4.0 * m, text);
            return;
        }
        let r = 11.0 * m;
        let (cx, cy) = (p.x + p.w - 5.0 * m - r, p.y + 5.0 * m + r);
        self.k.kruh(cx, cy, r, text);
        // fajka dvoma ťahmi
        let h = 2.2 * m;
        self.k.ciara((cx - 5.0 * m, cy), (cx - 1.5 * m, cy + 4.0 * m), h, pozadie);
        self.k.ciara((cx - 1.5 * m, cy + 4.0 * m), (cx + 5.5 * m, cy - 4.5 * m), h, pozadie);
    }

    fn priebeh(&mut self, x: f32, y: f32, w: f32, podiel: f32) {
        let m = self.m;
        let jemna = self.c(self.f.jemna);
        let akcent = self.c(self.f.akcent);
        self.k.obdlznik(x, y, w, 4.0 * m, 2.0 * m, jemna);
        self.k.obdlznik(x, y, (w * podiel.clamp(0.0, 1.0)).max(4.0 * m), 4.0 * m, 2.0 * m, akcent);
    }

    fn tlacidlo(&mut self, p: Plocha, t: &str, zvolene: bool, zamerane: bool, na_hlavicke: bool) {
        let m = self.m;
        let r = 10.0 * m;
        let (plocha, farba) = match (zvolene, na_hlavicke) {
            (true, true) => (self.c(self.f.na_hlavicke), self.c(self.f.hlavicka)),
            (true, false) => (self.c(self.f.zvolene), self.c(self.f.na_zvolenom)),
            (false, true) => (self.c(self.f.hlavicka), self.c(self.f.na_hlavicke)),
            (false, false) => (self.c(self.f.plocha_vyssia), self.c(self.f.text)),
        };
        if zvolene || !na_hlavicke {
            self.k.obdlznik(p.x, p.y, p.w, p.h, r, plocha);
            if !zvolene {
                let ciara = self.c(self.f.ciara);
                self.k.ram_dnu(p.x, p.y, p.w, p.h, r, 1.0 * m, ciara);
            }
        }
        let rz = self.rez(16.0, 550.0);
        let tw = self.k.sirka(t, rz).min(p.w - 8.0 * m);
        self.text(t, p.x + (p.w - tw) / 2.0, zakladna(p.y, p.h, rz), p.w - 8.0 * m, rz, farba);
        if zamerane {
            if na_hlavicke {
                let h = self.c(self.f.hviezda);
                let o = 3.0 * m;
                self.k.ram(p.x - o, p.y - o, p.w + 2.0 * o, p.h + 2.0 * o, r + o, 4.0 * m, h);
            } else {
                self.zamerany(p, r, false);
            }
        }
    }

    fn hviezda(&mut self, cx: f32, cy: f32, r: f32, farba: u32) {
        let mut body = Vec::new();
        for i in 0..8 {
            let uhol = std::f32::consts::FRAC_PI_4 * i as f32 - std::f32::consts::FRAC_PI_2;
            let d = if i % 2 == 0 { r } else { r * 0.32 };
            body.push((cx + d * uhol.cos(), cy + d * uhol.sin()));
        }
        self.k.mnohouholnik(&body, farba);
    }
}

impl ObrazovkaTvProgramu {
    /// Nakreslí obrazovku v mierke `mierka` (plocha `sirka_plochy` × 1080 bodov).
    pub fn kresli(&self, _v: &Vzhlad, mierka: f32) -> Kreslic {
        let f = rz::farby(&self.volby.tema, self.volby.noc);
        let w = self.w();
        let mut p = Pero { k: Kreslic::novy(w, H, mierka, f.pozadie.0), f, m: self.m(), noc: self.volby.noc };
        let r = self.rozvrh();
        // obsah (pod pevnou časťou orezaný)
        let px = |b: f32| (b * mierka).round().max(0.0) as usize;
        p.k.nastav_orez(Some((0, px(r.obsah_od), px(w), px(H))));
        for o in &r.ozdoby {
            self.kresli_ozdobu(&mut p, o, &r);
        }
        if self.zobrazenie == Zobrazenie::Stlpce {
            p.k.nastav_orez(Some((px(r.stlpce_od), px(r.obsah_od), px(w), px(H))));
        }
        for x in r.prvky.iter().filter(|x| !x.pevny) {
            self.kresli_prvok(&mut p, x);
        }
        p.k.nastav_orez(None);
        if self.zobrazenie == Zobrazenie::Prehlad {
            self.ciara_teraz(&mut p, &r);
        }
        if self.zobrazenie == Zobrazenie::Stlpce {
            self.hlavicka_stlpcov(&mut p, &r);
        }
        self.kresli_hlavicku(&mut p, &r);
        if let Some(l) = self.lista() {
            self.kresli_listu(&mut p, l);
        }
        if self.detail.is_some() {
            self.kresli_detail(&mut p);
        }
        if let Some(h) = &self.hlasenie {
            let m = p.m;
            let rz_ = p.rez(16.0, 550.0);
            let tw = p.k.sirka(h, rz_).min(w - 120.0 * m);
            let (bw, bh) = (tw + 48.0 * m, 56.0 * m);
            let (bx, by) = ((w - bw) / 2.0, H - 140.0 * m);
            let plocha = p.c(f.plocha_vyssia);
            let ciara = p.c(f.akcent);
            p.k.obdlznik(bx, by, bw, bh, 16.0 * m, plocha);
            p.k.ram_dnu(bx, by, bw, bh, 16.0 * m, 2.0 * m, ciara);
            let farba = p.c(f.text);
            p.text(h, bx + 24.0 * m, zakladna(by, bh, rz_), tw, rz_, farba);
        }
        p.k
    }

    fn kresli_hlavicku(&self, p: &mut Pero, r: &Rozvrh) {
        let m = p.m;
        let w = self.w();
        let f = p.f;
        // pod hlavičkou pozadie pevnej časti (prekryje posunutý obsah)
        let pozadie = p.c(f.pozadie);
        p.k.obdlznik(0.0, 0.0, w, r.obsah_od, 0.0, pozadie);
        let h = v(rz::HLAVICKA, m);
        let farba = p.c(f.hlavicka);
        p.k.obdlznik(0.0, 0.0, w, h.h, 0.0, farba);
        let z = v(rz::ZNAK, m);
        let hv = p.c(f.hviezda);
        p.hviezda(z.x + 12.0 * m, z.y + z.h / 2.0, 12.0 * m, hv);
        let na = p.c(f.na_hlavicke);
        // názov programu sa musí zmestiť pred karty zobrazení (písmo STONKA je širšie)
        let volne = v(rz::PONUKA, m).x - z.x - 34.0 * m - 10.0 * m;
        let mut rn = p.rez(21.0, 750.0);
        let sirka = p.k.sirka("TV program", rn);
        if sirka > volne {
            rn = p.rez(21.0 * volne / sirka, 750.0);
        }
        p.text("TV program", z.x + 34.0 * m, zakladna(z.y, z.h, rn), volne + 2.0 * m, rn, na);
        // požiadavka: riadok s nápovedou ovládania
        let q = v(rz::POZIADAVKA, m);
        let rq = p.rez(22.0, 500.0);
        let nap = p.c(f.hlavicka_napoveda);
        let pocet = self.oznacene.len();
        let t = if pocet > 0 {
            format!("Označené: {pocet} · O alebo žlté označí · OK detail · 1–6 zobrazenia")
        } else {
            "O alebo žlté označí reláciu na stiahnutie · OK detail · 1–6 zobrazenia".to_string()
        };
        p.text(&t, q.x, zakladna(q.y, q.h - 8.0 * m, rq), q.w, rq, nap);
        let ciara = p.c(f.hlavicka_ciara);
        let pod = plna(f.hlavicka_ciara, farba);
        let _ = ciara;
        p.k.obdlznik(q.x, q.y + q.h - 2.0 * m, q.w, 2.0 * m, 0.0, pod);
        // karty zobrazení, dni, prepínače
        for x in r.prvky.iter().filter(|x| x.pevny) {
            let zam = self.zameranie == x.ciel && self.detail.is_none();
            match &x.ciel {
                Ciel::Karta(zz) => p.tlacidlo(x.p, zz.nazov(), *zz == self.zobrazenie, zam, true),
                Ciel::Den(d) => p.tlacidlo(x.p, &self.nazov_dna(*d), *d == self.den, zam, false),
                Ciel::Skok(i) => {
                    let t = ["Teraz", "20:15", "22:00"][usize::from(*i).min(2)];
                    p.tlacidlo(x.p, t, false, zam, false);
                }
                Ciel::Hodiny(hh) => {
                    let t = if *hh >= 24 { "Celý deň".to_string() } else { format!("{hh} hodiny") };
                    p.tlacidlo(x.p, &t, self.hodin() == i64::from(*hh), zam, false);
                }
                Ciel::CastDna(i) => {
                    let t = Self::CASTI_DNA.get(*i).map_or("", |c| c.0);
                    p.tlacidlo(x.p, t, false, zam, false);
                }
                _ => {}
            }
        }
        // skupiny staníc: zatiaľ jedna (Všetky)
        let sk =
            if self.zobrazenie == Zobrazenie::Teraz { v(rz::SKUPINY_TERAZ, m) } else { v(rz::SKUPINY, m) };
        if self.zobrazenie != Zobrazenie::Teraz || r.obsah_od > sk.y + sk.h {
            let t = format!("Všetky stanice ({})", self.stanice.len());
            p.tlacidlo(Plocha::nova(sk.x, sk.y, sk.w.max(220.0 * m), sk.h), &t, true, false, false);
        }
    }

    fn kresli_ozdobu(&self, p: &mut Pero, o: &Ozdoba, r: &Rozvrh) {
        let m = p.m;
        let posun = |q: &Plocha, vodorovne: bool| {
            Plocha::nova(q.x - if vodorovne { self.posun_x } else { 0.0 }, q.y - self.posun_y, q.w, q.h)
        };
        let text = p.c(p.f.text);
        let tichy = p.c(p.f.text_tichy);
        match o {
            Ozdoba::Nadpis(q, t) => {
                let q = posun(q, false);
                let rz_ = p.rez(21.0, 700.0);
                p.text(t, q.x + 4.0 * m, zakladna(q.y, q.h, rz_), q.w, rz_, text);
                let ciara = p.c(p.f.ciara);
                p.k.obdlznik(q.x, q.y + q.h, q.w, 1.0 * m, 0.0, ciara);
            }
            Ozdoba::Stanica(q, t, false) => {
                let q = posun(q, false);
                let rz_ = p.rez(16.0, 650.0);
                p.text(t, q.x, zakladna(q.y, q.h, rz_), q.w - 8.0 * m, rz_, text);
            }
            // hlavička stĺpca sa kreslí zvlášť (ostáva hore)
            Ozdoba::Stanica(_, _, true) => {}
            Ozdoba::CastDna(q, t) => {
                let q = posun(q, false);
                let plocha = p.c(p.f.plocha);
                p.k.obdlznik(q.x, q.y, self.w() - rz::OKRAJ * m - q.x, q.h, 0.0, plocha);
                // zvislý nápis – písmená pod sebou (písmo nekreslí otočené)
                let rz_ = p.rez(13.0, 650.0);
                let mut y = q.y + 18.0 * m;
                for ch in t
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .take(((q.h - 20.0 * m) / (14.0 * m)).max(1.0) as usize)
                {
                    let s = ch.to_string();
                    let cw = p.k.sirka(&s, rz_);
                    p.k.text(&s, q.x + (q.w - cw) / 2.0, y, rz_, text);
                    y += 14.0 * m;
                }
                let _ = r;
            }
            Ozdoba::Os(q, od, do_) => {
                let q = posun(q, false);
                let rz_ = p.rez(14.0, 400.0);
                let ciara = p.c(p.f.ciara);
                p.k.obdlznik(q.x - 140.0 * m, q.y + q.h - 1.0 * m, q.w + 140.0 * m, 1.0 * m, 0.0, ciara);
                let krok = if do_ - od > 8 * 3600 { 3 * 3600 } else { 3600 };
                let mut t = od - self.pasmo.miestny(*od).rem_euclid(krok) + krok;
                if self.pasmo.miestny(*od).rem_euclid(krok) == 0 {
                    t = *od;
                }
                let teraz_x = (self.teraz >= *od && self.teraz < *do_)
                    .then(|| q.x + (self.teraz - od) as f32 / (do_ - od) as f32 * q.w);
                while t < *do_ {
                    let x = q.x + (t - od) as f32 / (do_ - od) as f32 * q.w;
                    let s = self.hhmm(t);
                    let sw = p.k.sirka(&s, rz_);
                    // hodina pod štítkom času teraz sa vynechá
                    if teraz_x.is_none_or(|tx| (tx - x).abs() > sw + 12.0 * m) {
                        p.k.text(&s, (x - sw / 2.0).max(q.x), zakladna(q.y, q.h, rz_), rz_, tichy);
                    }
                    t += krok;
                }
                if self.teraz >= *od && self.teraz < *do_ {
                    let x = q.x + (self.teraz - od) as f32 / (do_ - od) as f32 * q.w;
                    let rt = p.rez(14.0, 650.0);
                    let s = self.hhmm(self.teraz);
                    let sw = p.k.sirka(&s, rt) + 16.0 * m;
                    let ak = p.c(p.f.akcent);
                    let na = p.c(p.f.na_akcente);
                    p.k.obdlznik(x - sw / 2.0, q.y + 4.0 * m, sw, q.h - 6.0 * m, 6.0 * m, ak);
                    p.k.text(&s, x - sw / 2.0 + 8.0 * m, zakladna(q.y + 4.0 * m, q.h - 6.0 * m, rt), rt, na);
                }
            }
            Ozdoba::PlagatyNadpis(q) => {
                let q = posun(q, false);
                let rz_ = p.rez(21.0, 750.0);
                p.text("Dnes", q.x, q.y + rz_.velkost + 4.0 * m, q.w, rz_, text);
                p.text("večer", q.x, q.y + 2.0 * rz_.velkost + 12.0 * m, q.w, rz_, text);
            }
            Ozdoba::Oznam(q, t) => {
                let q = posun(q, false);
                let rz_ = p.rez(15.0, 400.0);
                p.text(t, q.x + 8.0 * m, zakladna(q.y, q.h.min(60.0 * m), rz_), q.w - 16.0 * m, rz_, tichy);
            }
        }
    }

    fn farby_druhu(&self, p: &Pero, d: Druh) -> FarbyDruhu {
        rz::farby_druhu(d, p.noc, self.volby.farby_druhov, p.f)
    }

    fn kresli_prvok(&self, p: &mut Pero, x: &Prvok) {
        let Some((stanica, od)) = x.ciel.relacia() else { return };
        let Some(r) = self.relacia(stanica, od) else { return };
        let q = self.na_obrazovke(x);
        if q.y > H || q.y + q.h < 0.0 {
            return;
        }
        let m = p.m;
        let zam = self.zameranie == x.ciel && self.detail.is_none();
        let ozn = self.je_oznacena(r);
        let fd = self.farby_druhu(p, r.druh);
        let vaha = vaha(r, "filmy");
        let text = p.c(p.f.text);
        let tichy = p.c(p.f.text_tichy);
        let bezi = r.bezi(self.teraz);
        let podiel = (self.teraz - r.od) as f32 / (r.do_ - r.od).max(1) as f32;
        let meno_st = self.stanica(&r.stanica).map_or("", |s| s.meno.as_str()).to_string();
        let polomer = match x.druh {
            DruhPrvku::Plagat | DruhPrvku::KartaBezi => 12.0 * m,
            DruhPrvku::Policko if vaha >= 3 => 8.0 * m,
            DruhPrvku::Policko => 3.0 * m,
            _ => 8.0 * m,
        };
        match x.druh {
            DruhPrvku::Plagat => {
                let pl = p.c(fd.plocha);
                let na = p.c(fd.na_ploche);
                p.k.obdlznik(q.x, q.y, q.w, q.h, polomer, pl);
                let vn = 14.0 * m;
                let ru = p.rez(14.0, 450.0);
                let rn = p.rez(if r.nazov.chars().count() > 16 { 18.0 } else { 22.0 }, 760.0);
                let y_nazov = q.y + q.h - 62.0 * m;
                p.text(&udaje(r), q.x + vn, y_nazov - 36.0 * m, q.w - 2.0 * vn, ru, na);
                p.text(&r.nazov, q.x + vn, y_nazov, q.w - 2.0 * vn, rn, na);
                let rc = p.rez(14.0, 650.0);
                let kde = format!("{} {}", self.hhmm(r.od), meno_st);
                let d = dlzka((r.do_ - r.od) / 60);
                let dw = p.k.sirka(&d, rc);
                p.text(&kde, q.x + vn, q.y + q.h - 30.0 * m, q.w - 2.0 * vn - dw - 10.0 * m, rc, na);
                p.k.text(&d, q.x + q.w - vn - dw, q.y + q.h - 30.0 * m, rc, na);
                if bezi {
                    p.priebeh(q.x + vn, q.y + q.h - 16.0 * m, q.w - 2.0 * vn, podiel);
                }
            }
            DruhPrvku::KartaBezi => {
                if vaha >= 3 {
                    let pl = p.c(fd.plocha);
                    p.k.obdlznik(q.x, q.y, q.w, q.h, polomer, pl);
                } else {
                    let pl = p.c(p.f.plocha);
                    let ci = p.c(p.f.ciara);
                    p.k.obdlznik(q.x, q.y, q.w, q.h, polomer, pl);
                    p.k.ram_dnu(q.x, q.y, q.w, q.h, polomer, 1.0 * m, ci);
                    let sy = p.c(fd.syta);
                    p.k.obdlznik(q.x, q.y + 6.0 * m, 4.0 * m, q.h - 12.0 * m, 2.0 * m, sy);
                }
                let (fn_, fu) =
                    if vaha >= 3 { (p.c(fd.na_ploche), p.c(fd.na_ploche)) } else { (text, tichy) };
                let vn = 15.0 * m;
                let rn = p.rez(if vaha >= 3 { 25.0 } else { 21.0 }, if vaha >= 3 { 750.0 } else { 650.0 });
                p.text(&r.nazov, q.x + vn, q.y + 13.0 * m + rn.velkost * 1.2, q.w - 2.0 * vn, rn, fn_);
                let ru = p.rez(14.0, 450.0);
                let u = format!("{}–{} · {}", self.hhmm(r.od), self.hhmm(r.do_), udaje(r));
                p.text(&u, q.x + vn, q.y + 13.0 * m + rn.velkost * 1.2 + 26.0 * m, q.w - 2.0 * vn, ru, fu);
                p.priebeh(q.x + vn, q.y + q.h - 38.0 * m, q.w - 2.0 * vn, podiel);
                let ost = (r.do_ - self.teraz).max(0) / 60;
                let t = if self.teraz - r.od < 300 {
                    "práve začalo".to_string()
                } else {
                    format!("ešte {}", dlzka(ost))
                };
                let rk = p.rez(14.0, 600.0);
                p.text(&t, q.x + vn, q.y + q.h - 13.0 * m, q.w - 2.0 * vn, rk, fu);
            }
            DruhPrvku::KartaDalej | DruhPrvku::Riadok | DruhPrvku::Titul => {
                if zam {
                    let jm = p.c(p.f.jemnejsia);
                    p.k.obdlznik(q.x, q.y, q.w, q.h, polomer, jm);
                }
                let rc = p.rez(16.0, 450.0);
                let cas_w = 60.0 * m;
                let (x0, nazov_w) = if x.druh == DruhPrvku::Titul {
                    (q.x + 8.0 * m, q.w - 16.0 * m)
                } else {
                    (q.x + 6.0 * m + cas_w, q.w - cas_w - 12.0 * m)
                };
                if x.druh != DruhPrvku::Titul {
                    p.k.cisla(&self.hhmm(r.od), q.x + 6.0 * m, q.y + 8.0 * m + rc.velkost * 1.15, rc, tichy);
                }
                let rn = p.rez(
                    16.0,
                    if vaha >= 3 {
                        740.0
                    } else if vaha == 2 {
                        620.0
                    } else {
                        450.0
                    },
                );
                p.text(
                    &r.nazov,
                    x0,
                    q.y + 8.0 * m + rn.velkost * 1.15,
                    nazov_w,
                    rn,
                    if vaha == 0 { tichy } else { text },
                );
                let ru = p.rez(14.0, 450.0);
                let u = match x.druh {
                    DruhPrvku::KartaDalej => udaje(r),
                    DruhPrvku::Titul => {
                        format!("{} {} · {}", self.nazov_dna(self.den_relacie(r)), self.hhmm(r.od), meno_st)
                    }
                    _ => format!("{meno_st} · {}", udaje(r)),
                };
                let sy = p.c(fd.syta);
                p.k.obdlznik(x0, q.y + 8.0 * m + rn.velkost * 1.15 + 9.0 * m, 8.0 * m, 8.0 * m, 1.5 * m, sy);
                p.text(
                    &u,
                    x0 + 14.0 * m,
                    q.y + 8.0 * m + rn.velkost * 1.15 + 18.0 * m,
                    nazov_w - 14.0 * m,
                    ru,
                    tichy,
                );
                if bezi {
                    p.priebeh(x0, q.y + q.h - 6.0 * m, (nazov_w * 0.5).min(200.0 * m), podiel);
                }
            }
            DruhPrvku::Polozka => {
                match vaha {
                    3 => {
                        let pl = p.c(fd.plocha);
                        p.k.obdlznik(q.x, q.y, q.w, q.h, 9.0 * m, pl);
                    }
                    2 => {
                        let sy = p.c(fd.syta);
                        p.k.obdlznik(q.x, q.y, 3.0 * m, q.h, 1.5 * m, sy);
                    }
                    _ => {}
                }
                let (fn_, fu) =
                    if vaha >= 3 { (p.c(fd.na_ploche), p.c(fd.na_ploche)) } else { (text, tichy) };
                let rc = p.rez(14.0, 450.0);
                let vn = 8.0 * m;
                let y1 = q.y + 6.0 * m + rc.velkost * 1.3;
                let cw = p.k.cisla(&self.hhmm(r.od), q.x + vn, y1, rc, fu) - q.x;
                let rn = p.rez(16.0, if vaha >= 3 { 750.0 } else { 620.0 });
                p.text(&r.nazov, q.x + cw + 6.0 * m, y1, q.w - cw - vn - 6.0 * m, rn, fn_);
                let ru = p.rez(14.0, 450.0);
                p.text(&udaje(r), q.x + cw + 6.0 * m, y1 + 22.0 * m, q.w - cw - vn - 6.0 * m, ru, fu);
                if self.volby.podrobne
                    && let Some(o) = &r.opis
                {
                    p.text(o, q.x + cw + 6.0 * m, y1 + 42.0 * m, q.w - cw - vn - 6.0 * m, ru, fu);
                }
                if bezi {
                    p.priebeh(q.x + cw + 6.0 * m, q.y + q.h - 6.0 * m, q.w - cw - vn - 6.0 * m, podiel);
                }
            }
            DruhPrvku::Policko => self.kresli_policko(p, r, q, vaha, &fd),
            _ => {}
        }
        if r.do_ <= self.teraz && self.den == 0 {
            // skončená: priehľadnosť 0,78 (zmiešanie s pozadím)
            let poz = p.f.pozadie.0;
            p.k.obdlznik_a(q.x, q.y, q.w, q.h, polomer, poz, 56.0);
        }
        if ozn {
            p.oznaceny(q, polomer);
        }
        if zam {
            p.zamerany(q, polomer, x.druh == DruhPrvku::Policko);
        }
    }

    /// Deň relácie (posun od dneška).
    fn den_relacie(&self, r: &Relacia) -> i64 {
        (r.od - self.zaciatok_dna(0)).div_euclid(86_400)
    }

    fn kresli_policko(&self, p: &mut Pero, r: &Relacia, q: Plocha, vaha: u8, fd: &FarbyDruhu) {
        let m = p.m;
        let text = p.c(p.f.text);
        let tichy = p.c(p.f.text_tichy);
        match vaha {
            3 => {
                let pl = p.c(fd.plocha);
                p.k.obdlznik(q.x, q.y, q.w, q.h, 8.0 * m, pl);
            }
            2 => {
                let tp = p.c(fd.ticha_plocha);
                let sy = p.c(fd.syta);
                p.k.obdlznik(q.x, q.y, q.w, q.h, 3.0 * m, tp);
                p.k.obdlznik(q.x, q.y, (4.0 * m).min(q.w), q.h, 2.0 * m, sy);
            }
            _ => {
                let ci = p.c(p.f.ciara);
                p.k.obdlznik(q.x, q.y, 1.0 * m, q.h, 0.0, ci);
            }
        }
        let (fn_, fu) = if vaha >= 3 {
            (p.c(fd.na_ploche), p.c(fd.na_ploche))
        } else {
            (if vaha == 0 { tichy } else { text }, tichy)
        };
        let w = q.w / m;
        let vn = if vaha == 2 { 10.0 * m } else { 8.0 * m };
        if w < 26.0 {
            return;
        }
        if w < 52.0 {
            let sy = p.c(fd.syta);
            p.k.obdlznik(
                q.x + (q.w - 10.0 * m) / 2.0,
                q.y + (q.h - 10.0 * m) / 2.0,
                10.0 * m,
                10.0 * m,
                2.0 * m,
                sy,
            );
            return;
        }
        let rn = match vaha {
            3 => p.rez(18.0, 750.0),
            2 => p.rez(16.0, 620.0),
            1 => p.rez(16.0, 450.0),
            _ => p.rez(14.0, 450.0),
        };
        let y1 = q.y + 6.0 * m + rn.velkost * 1.25;
        p.text(&r.nazov, q.x + vn, y1, q.w - 2.0 * vn, rn, fn_);
        if w >= 104.0 {
            let ru = p.rez(14.0, 450.0);
            let u = if w >= 156.0 { format!("{} · {}", self.hhmm(r.od), udaje(r)) } else { self.hhmm(r.od) };
            p.text(&u, q.x + vn, q.y + q.h - 9.0 * m, q.w - 2.0 * vn, ru, fu);
        }
    }

    fn ciara_teraz(&self, p: &mut Pero, r: &Rozvrh) {
        let Some((q, od, do_)) = r.ozdoby.iter().find_map(|o| match o {
            Ozdoba::Os(q, od, do_) => Some((*q, *od, *do_)),
            _ => None,
        }) else {
            return;
        };
        if self.teraz < od || self.teraz >= do_ {
            return;
        }
        let m = p.m;
        let x = q.x + (self.teraz - od) as f32 / (do_ - od) as f32 * q.w;
        let y0 = (q.y + q.h - self.posun_y).max(r.obsah_od);
        let ak = p.c(p.f.akcent);
        if y0 < H {
            p.k.obdlznik(x - 1.0 * m, y0, 2.0 * m, H - y0, 0.0, ak);
        }
    }

    fn hlavicka_stlpcov(&self, p: &mut Pero, r: &Rozvrh) {
        let m = p.m;
        let st = v(rz::STANICA_STLPCA, m);
        let poz = p.c(p.f.pozadie);
        p.k.obdlznik(0.0, st.y, self.w(), st.h + 4.0 * m, 0.0, poz);
        let text = p.c(p.f.text);
        let ci = p.c(p.f.text);
        let rz_ = p.rez(16.0, 650.0);
        for o in &r.ozdoby {
            if let Ozdoba::Stanica(q, t, true) = o {
                let x = q.x - self.posun_x;
                if x + q.w < r.stlpce_od || x > self.w() {
                    continue;
                }
                let x0 = x.max(r.stlpce_od);
                p.text(
                    t,
                    x0 + 6.0 * m,
                    zakladna(q.y, q.h, rz_),
                    (x + q.w - x0 - 12.0 * m).max(0.0),
                    rz_,
                    text,
                );
            }
        }
        p.k.obdlznik(rz::OKRAJ * m, st.y + st.h, self.w() - 2.0 * rz::OKRAJ * m, 1.5 * m, 0.0, ci);
    }

    fn kresli_listu(&self, p: &mut Pero, l: Plocha) {
        let m = p.m;
        let pl = p.c(p.f.plocha_vyssia);
        let ci = p.c(p.f.ciara);
        p.k.tien_mimo(l.x, l.y, l.w, l.h, 16.0 * m, 6.0 * m, 18.0 * m, if p.noc { 90 } else { 40 });
        p.k.obdlznik(l.x, l.y, l.w, l.h, 16.0 * m, pl);
        p.k.ram_dnu(l.x, l.y, l.w, l.h, 16.0 * m, 1.0 * m, ci);
        let n = self.oznacene.len();
        let slovo = match n {
            1 => "relácia",
            2..=4 => "relácie",
            _ => "relácií",
        };
        let rz_ = p.rez(16.0, 650.0);
        let text = p.c(p.f.text);
        p.text(
            &format!("Označené: {n} {slovo}"),
            l.x + 20.0 * m,
            zakladna(l.y, l.h, rz_),
            l.w * 0.45,
            rz_,
            text,
        );
        let b = Plocha::nova(l.x + l.w * 0.48, l.y + 11.0 * m, l.w * 0.52 - 11.0 * m, l.h - 22.0 * m);
        let ak = p.c(p.f.akcent);
        let na = p.c(p.f.na_akcente);
        p.k.obdlznik(b.x, b.y, b.w, b.h, 10.0 * m, ak);
        let rb = p.rez(16.0, 550.0);
        let t = "Návrh k stiahnutiu";
        let tw = p.k.sirka(t, rb).min(b.w);
        p.text(t, b.x + (b.w - tw) / 2.0, zakladna(b.y, b.h, rb), b.w, rb, na);
        if self.zameranie == Ciel::Lista {
            p.zamerany(l, 16.0 * m, false);
        }
    }

    fn kresli_detail(&self, p: &mut Pero) {
        let Some((stanica, od)) = self.detail() else { return };
        let Some(r) = self.relacia(stanica, od) else { return };
        let m = p.m;
        let zaves = p.f.zaves;
        p.k.obdlznik_a(0.0, 0.0, self.w(), H, 0.0, zaves.0, f32::from(zaves.1));
        let o = self.okno_detailu();
        let poz = p.c(p.f.pozadie);
        p.k.tien_mimo(o.x, o.y, o.w, o.h, 18.0 * m, 10.0 * m, 28.0 * m, if p.noc { 90 } else { 50 });
        p.k.obdlznik(o.x, o.y, o.w, o.h, 18.0 * m, poz);
        let fd = self.farby_druhu(p, r.druh);
        let pl = p.c(fd.plocha);
        let na = p.c(fd.na_ploche);
        let zh = rz::ZAHLAVIE_DETAILU_H * m;
        p.k.obdlznik(o.x, o.y, o.w, zh, 18.0 * m, pl);
        p.k.obdlznik(o.x, o.y + zh - 18.0 * m, o.w, 18.0 * m, 0.0, pl);
        let vn = 26.0 * m;
        let ru = p.rez(14.0, 450.0);
        p.text(&udaje(r), o.x + vn, o.y + vn + ru.velkost, o.w - 2.0 * vn, ru, na);
        let rn = p.rez(30.0, 750.0);
        p.text(&r.nazov, o.x + vn, o.y + zh - vn, o.w - 2.0 * vn, rn, na);
        let text = p.c(p.f.text);
        let tichy = p.c(p.f.text_tichy);
        let st = self.stanica(&r.stanica);
        let mut y = o.y + zh + 34.0 * m;
        let rk = p.rez(16.0, 600.0);
        let kde = format!(
            "{} {}–{} · {} · {}",
            self.nazov_dna(self.den_relacie(r)),
            self.hhmm(r.od),
            self.hhmm(r.do_),
            dlzka((r.do_ - r.od) / 60),
            st.map_or("", |s| s.meno.as_str())
        );
        p.text(&kde, o.x + vn, y, o.w - 2.0 * vn, rk, text);
        y += 28.0 * m;
        if let Some(e) = r.podnazov.as_deref().filter(|_| r.cast.is_some() || r.druh == Druh::Serial) {
            p.text(e, o.x + vn, y, o.w - 2.0 * vn, rk, text);
            y += 26.0 * m;
        }
        if let Some(op) = &r.opis {
            let rz_ = p.rez(15.0, 400.0);
            for riadok in orchidea_vzhlad::prvky_tv::zalom(&p.k, op, o.w - 2.0 * vn, rz_).iter().take(6) {
                p.k.text(riadok, o.x + vn, y, rz_, tichy);
                y += 22.0 * m;
            }
            y += 6.0 * m;
        }
        if !r.zanre.is_empty() {
            p.text(&format!("Žánre: {}", r.zanre.join(", ")), o.x + vn, y, o.w - 2.0 * vn, ru, tichy);
            y += 22.0 * m;
        }
        let archiv = st.map_or(0, |s| s.archiv_dni);
        let stav = if self.je_oznacena(r) {
            "Označená – je v návrhu k stiahnutiu.".to_string()
        } else {
            match super::obrazovka::dovod_oznacenia(r, archiv, self.teraz) {
                Ok(true) => format!("Stanica má archív {archiv} dní – reláciu stiahneš po odvysielaní."),
                Ok(false) => format!("V archíve stanice ({archiv} dní) – dá sa stiahnuť."),
                Err(d) => d,
            }
        };
        p.text(&stav, o.x + vn, y + 6.0 * m, o.w - 2.0 * vn, rk, text);
        let tl = self.tlacidla_detailu();
        let zam = self.detail.as_ref().map_or(0, |d| d.tlacidlo);
        for (i, (b, (t, oznac))) in self.tlacidla_detailu_plochy().into_iter().zip(tl.iter()).enumerate() {
            if *oznac {
                let ak = p.c(p.f.akcent);
                let nak = p.c(p.f.na_akcente);
                p.k.obdlznik(b.x, b.y, b.w, b.h, 10.0 * m, ak);
                let rb = p.rez(16.0, 550.0);
                let tw = p.k.sirka(t, rb).min(b.w);
                p.text(t, b.x + (b.w - tw) / 2.0, zakladna(b.y, b.h, rb), b.w, rb, nak);
                if i == zam {
                    p.zamerany(b, 10.0 * m, false);
                }
            } else {
                p.tlacidlo(b, t, false, i == zam, false);
            }
        }
    }
}

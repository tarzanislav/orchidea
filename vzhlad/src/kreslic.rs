//! Kreslenie dizajnového systému do plátna – tvary určené vzdialenosťou (zaoblené obdĺžniky, kruhy, úsečky)
//! s vyhladeným okrajom, písmo STONKA, ikony a obraz. Všetky súradnice sú v **bodoch**; plátno má
//! `mierka`-krát viac obrazových bodov (100 % = 1, 200 % = 2 pre HiDPI). Čo sa nakreslí tu, uvidí človek
//! rovnako v návrhu aj v programe.

use crate::ikony::Ikona;
use crate::kontrast::{linearne, pomer};
use crate::miery::{Rez, TAH_IKONY};
use orchidea_pismo::{Farba, Pismo, Platno, zmiesaj};
use std::cell::Cell;

thread_local! {
    static MERAT: Cell<bool> = const { Cell::new(false) };
}

/// Zapne alebo vypne **meranie kontrastu nakresleného textu a ikôn** pre kresliče, ktoré sa potom vytvoria v tomto
/// vlákne. Len pre skúšky a návrh – program ho nezapína (chladný systém: pri kreslení nič navyše).
pub fn merat_kontrast(zapnute: bool) {
    MERAT.with(|m| m.set(zapnute));
}

/// Nakreslený text alebo ikona a jeho kontrast podľa WCAG 2.2 voči tomu, **čo bolo naozaj pod ním** (plocha,
/// fotka, plagát, farba z obalu, priesvitná clona) – nielen voči farbe z tabuľky témy.
#[derive(Debug, Clone, PartialEq)]
pub struct Meranie {
    /// text, pri ikone jej popis
    pub co: String,
    pub ikona: bool,
    pub farba: Farba,
    /// výška veľkého písmena v bodoch (pri ikone jej rozmer)
    pub velkost: f32,
    /// zmeraná plocha v bodoch: pri texte pás od základnej čiary po výšku veľkých písmen, pri ikone živá plocha
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// najhorší kontrast voči jednému obrazovému bodu pod textom
    pub najmensi: f64,
    /// kontrast, ktorý splní 98 % bodov pod textom (ukazuje, či je najhorší bod len okraj alebo celé pozadie)
    pub percentil_2: f64,
}

/// Kam clona plynulo ubúda za svojím obdĺžnikom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmerPrechodu {
    Doprava,
    Nadol,
    Nahor,
}

/// Kreslič s plátnom, písmom a mierkou.
#[derive(Debug)]
pub struct Kreslic {
    pub p: Platno,
    pub pismo: Pismo,
    pub mierka: f32,
    /// merania kontrastu (len ak bolo pri vytvorení zapnuté [`merat_kontrast`])
    pub merania: Option<Vec<Meranie>>,
    /// H84: kreslenie mení len body v tomto obdĺžniku (x0, y0, x1, y1 v obrazových bodoch, bez x1 a y1);
    /// `None` = celé plátno. Pozri [`Kreslic::nastav_orez`].
    orez: Option<(usize, usize, usize, usize)>,
}

impl Kreslic {
    /// Plátno `w × h` bodov v mierke `mierka`, vyplnené farbou `f`.
    pub fn novy(w: f32, h: f32, mierka: f32, f: Farba) -> Kreslic {
        let (pw, ph) = ((w * mierka).round() as usize, (h * mierka).round() as usize);
        let merania = MERAT.with(Cell::get).then(Vec::new);
        Kreslic { p: Platno::nove(pw, ph, f), pismo: Pismo::stonka(), mierka, merania, orez: None }
    }

    /// H84: obmedzí kreslenie na obdĺžnik (x0, y0, x1, y1 v obrazových bodoch, bez x1 a y1; `None` = celé plátno) –
    /// prekreslenie len zmeneného výrezu (OSD a titulky nad videom). Každý bod vnútri je bod po bode rovnaký ako pri
    /// kreslení bez orezania (tvary počítajú každý bod samostatne, len sa preskočia body mimo); body mimo ostanú.
    /// Neorezáva sa: [`Kreslic::potrebna_clona`] a merania kontrastu (čítajú aj body mimo) ani priamy prístup
    /// k plátnu `p` – výrez preto len pre kreslenie, ktoré od obsahu plátna nezávisí.
    pub fn nastav_orez(&mut self, orez: Option<(usize, usize, usize, usize)>) {
        self.orez = orez;
    }

    /// H120: aktuálne orezanie ([`Kreslic::nastav_orez`]) – napr. podklad v pamäti sa kreslí celý bez neho.
    pub fn orez(&self) -> Option<(usize, usize, usize, usize)> {
        self.orez
    }

    /// Hranice kreslenia v obrazových bodoch (x0, y0, x1, y1) – orezanie ([`Kreslic::nastav_orez`]) v plátne.
    fn hranice(&self) -> (i32, i32, i32, i32) {
        let (w, h) = (self.p.sirka, self.p.vyska);
        let (x0, y0, x1, y1) = self.orez.unwrap_or((0, 0, w, h));
        let (x0, y0) = (x0.min(w), y0.min(h));
        (x0 as i32, y0 as i32, x1.clamp(x0, w) as i32, y1.clamp(y0, h) as i32)
    }

    /// H57: pripraví kreslič na nové kreslenie `w × h` bodov v jeho mierke – pri rovnakom rozmere plátno aj písmo
    /// (pamäť znakov) ostanú, nová pamäť (8 MB pri 1080p) len pri inom rozmere; merania podľa [`merat_kontrast`].
    /// Obsah plátna sa nemaže – kreslenie obrazovky ho celé prekryje (pozadie).
    pub fn priprav(&mut self, w: f32, h: f32, f: Farba) {
        let (pw, ph) = ((w * self.mierka).round() as usize, (h * self.mierka).round() as usize);
        if (self.p.sirka, self.p.vyska) != (pw, ph) {
            self.p = Platno::nove(pw, ph, f);
        }
        self.merania = MERAT.with(Cell::get).then(Vec::new);
    }

    /// Zmeria kontrast farby `farba` voči bodom plátna v obdĺžniku (v bodoch) – volá sa **pred** nakreslením.
    #[allow(clippy::too_many_arguments)]
    fn zmeraj(&mut self, co: &str, ikona: bool, farba: Farba, velkost: f32, x: f32, y: f32, w: f32, h: f32) {
        if self.merania.is_none() || w <= 0.0 || h <= 0.0 {
            return;
        }
        let m = self.mierka;
        let x0 = ((x * m).floor().max(0.0) as usize).min(self.p.sirka);
        let x1 = (((x + w) * m).ceil().max(0.0) as usize).min(self.p.sirka);
        let y0 = ((y * m).floor().max(0.0) as usize).min(self.p.vyska);
        let y1 = (((y + h) * m).ceil().max(0.0) as usize).min(self.p.vyska);
        let mut k: Vec<f64> = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for r in y0..y1 {
            k.extend(
                self.p.body[r * self.p.sirka + x0..r * self.p.sirka + x1].iter().map(|&b| pomer(farba, b)),
            );
        }
        if k.is_empty() {
            // celý mimo plátna: zapíše sa aj tak (bez kontrastu), aby skúška bezpečnej plochy text nestratila
            k.push(f64::INFINITY);
        }
        k.sort_by(f64::total_cmp);
        let zaznam = Meranie {
            co: co.to_string(),
            ikona,
            farba,
            velkost,
            x,
            y,
            w,
            h,
            najmensi: k[0],
            percentil_2: k[k.len() / 50],
        };
        if let Some(v) = self.merania.as_mut() {
            v.push(zaznam);
        }
    }

    /// Šírka a výška v bodoch.
    pub fn rozmer(&self) -> (f32, f32) {
        (self.p.sirka as f32 / self.mierka, self.p.vyska as f32 / self.mierka)
    }

    /// Vyplní tvar daný vzdialenosťou v obrazových bodoch (záporná = vnútri); `a` = krytie 0–255.
    #[allow(clippy::too_many_arguments)]
    fn tvar(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, f: Farba, a: f32, d: impl Fn(f32, f32) -> f32) {
        self.tvar_s_vnutrom(x0, y0, x1, y1, f, a, d, |_, _| false);
    }

    /// Ako [`Kreslic::tvar`], ale body (stred bodu), pre ktoré `plne` vráti `true`, tvar **iste celé pokrýva**
    /// (vzdialenosť ≤ −0,5) – vzdialenosť sa pre ne nepočíta (H27: chladný systém, odozva ovládača).
    ///
    /// H84: `plne` musí byť v každom riadku jeden súvislý úsek (vnútro zaobleného obdĺžnika – kríž – je) – úsek sa
    /// nájde z oboch strán (každý bod mimo neho sa skúsi raz, ako doteraz) a vnútro sa vyplní bez ďalšieho výpočtu.
    #[allow(clippy::too_many_arguments)]
    fn tvar_s_vnutrom(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        f: Farba,
        a: f32,
        d: impl Fn(f32, f32) -> f32,
        plne: impl Fn(f32, f32) -> bool,
    ) {
        let (ox0, oy0, ox1, oy1) = self.hranice();
        let plne_a = bajt(a);
        let (xa, xb) = ((x0.floor() as i32 - 1).max(ox0), ((x1.ceil() as i32) + 1).min(ox1));
        if xa >= xb {
            return;
        }
        let sirka = self.p.sirka;
        for y in (y0.floor() as i32 - 1).max(oy0)..((y1.ceil() as i32) + 1).min(oy1) {
            let by = y as f32 + 0.5;
            // úsek vnútra [vl, vp): zľava po prvý plný bod, sprava po posledný
            let mut vl = xa;
            while vl < xb && !plne(vl as f32 + 0.5, by) {
                vl += 1;
            }
            let mut vp = xb;
            while vp > vl && !plne((vp - 1) as f32 + 0.5, by) {
                vp -= 1;
            }
            let riadok = &mut self.p.body[y as usize * sirka..(y as usize + 1) * sirka];
            zmiesaj_usek(&mut riadok[vl as usize..vp as usize], f, plne_a);
            for x in (xa..vl).chain(vp..xb) {
                let k = (0.5 - d(x as f32 + 0.5, by)).clamp(0.0, 1.0);
                if k > 0.0 {
                    let i = x as usize;
                    riadok[i] = zmiesaj(riadok[i], f, bajt(k * a));
                }
            }
        }
    }

    /// H87: ako [`Kreslic::tvar`], ale body (stred bodu), pre ktoré `diera` vráti `true`, tvar **iste nepokrýva**
    /// (krytie 0 – bod by sa nezmenil) – vzdialenosť sa pre ne nepočíta (vnútro rámu zamerania, kruhu prepínača).
    /// `diera` musí byť v každom riadku jeden súvislý úsek – nájde sa z oboch strán ako vnútro v
    /// [`Kreslic::tvar_s_vnutrom`]. Bod po bode rovnaké ako [`Kreslic::tvar`].
    #[allow(clippy::too_many_arguments)]
    fn tvar_s_dierou(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        f: Farba,
        a: f32,
        d: impl Fn(f32, f32) -> f32,
        diera: impl Fn(f32, f32) -> bool,
    ) {
        let (ox0, oy0, ox1, oy1) = self.hranice();
        let (xa, xb) = ((x0.floor() as i32 - 1).max(ox0), ((x1.ceil() as i32) + 1).min(ox1));
        if xa >= xb {
            return;
        }
        let sirka = self.p.sirka;
        for y in (y0.floor() as i32 - 1).max(oy0)..((y1.ceil() as i32) + 1).min(oy1) {
            let by = y as f32 + 0.5;
            // úsek diery [dl, dp): zľava po prvý bod diery, sprava po posledný
            let mut dl = xa;
            while dl < xb && !diera(dl as f32 + 0.5, by) {
                dl += 1;
            }
            let mut dp = xb;
            while dp > dl && !diera((dp - 1) as f32 + 0.5, by) {
                dp -= 1;
            }
            let riadok = &mut self.p.body[y as usize * sirka..(y as usize + 1) * sirka];
            for x in (xa..dl).chain(dp..xb) {
                let k = (0.5 - d(x as f32 + 0.5, by)).clamp(0.0, 1.0);
                if k > 0.0 {
                    let i = x as usize;
                    riadok[i] = zmiesaj(riadok[i], f, bajt(k * a));
                }
            }
        }
    }

    /// Zaoblený obdĺžnik.
    pub fn obdlznik(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, f: Farba) {
        self.obdlznik_a(x, y, w, h, r, f, 255.0);
    }

    /// Zaoblený obdĺžnik s krytím `a` (0–255).
    #[allow(clippy::too_many_arguments)]
    pub fn obdlznik_a(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, f: Farba, a: f32) {
        let m = self.mierka;
        let (x, y, w, h, r) = (x * m, y * m, w * m, h * m, r * m);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let r = r.min(hx).min(hy);
        let d = |px: f32, py: f32| zaobleny(px - cx, py - cy, hx, hy, r);
        self.tvar_v(x, y, x + w, y + h, f, a, d);
    }

    /// Vrstvy mäkkého tieňa ikony: `n` zaoblených obdĺžnikov čiernou s krytím `sila` – vrstva `i` je
    /// `obdlznik_a(x − e/2, y + posun − e/2, s + e, s + e, r + e/2, čierna, sila)` pre `e = rozsah · (1 − i/n)`.
    /// Bod po bode ako `n` takých volaní za sebou. Po riadkoch: každá vrstva nájde svoj plný úsek ako
    /// [`Kreslic::tvar_v`] (krytie okrajových bodov si zapamätá); potom sa vrstvy v tom istom poradí použijú na svoje
    /// okraje a na časť plného úseku mimo **spoločného** plného úseku všetkých vrstiev – ten dostane `n`-krát
    /// zmiešanie s čiernou naraz z tabuľky pre kanál (ako [`Kreslic::tien`]). Každý bod tak dostane tie isté
    /// zmiešania v tom istom poradí. Doteraz každá vrstva vyplnila celú plochu ikony (ikony Domova – 24 % kreslenia).
    #[allow(clippy::too_many_arguments)]
    pub fn vrstvy_tiena(
        &mut self,
        x: f32,
        y: f32,
        s: f32,
        r: f32,
        posun: f32,
        rozsah: f32,
        n: usize,
        sila: f32,
    ) {
        if n == 0 {
            return;
        }
        let m = self.mierka;
        let (ox0, oy0, ox1, oy1) = self.hranice();
        // vrstva v obrazových bodoch – tie isté výpočty ako `obdlznik_a` a rozsah riadkov a stĺpcov ako `tvar_v`
        struct Vrstva {
            cx: f32,
            cy: f32,
            hx: f32,
            hy: f32,
            r: f32,
            xa: i32,
            xb: i32,
            ya: i32,
            yb: i32,
        }
        let vrstvy: Vec<Vrstva> = (0..n)
            .map(|i| {
                let e = rozsah * (1.0 - i as f32 / n as f32);
                let (vx, vy, w, h, rr) = (x - e / 2.0, y + posun - e / 2.0, s + e, s + e, r + e / 2.0);
                let (vx, vy, w, h, rr) = (vx * m, vy * m, w * m, h * m, rr * m);
                let (cx, cy, hx, hy) = (vx + w / 2.0, vy + h / 2.0, w / 2.0, h / 2.0);
                Vrstva {
                    cx,
                    cy,
                    hx,
                    hy,
                    r: rr.min(hx).min(hy),
                    xa: (vx.floor() as i32 - 1).max(ox0),
                    xb: ((vx + w).ceil() as i32 + 1).min(ox1),
                    ya: (vy.floor() as i32 - 1).max(oy0),
                    yb: ((vy + h).ceil() as i32 + 1).min(oy1),
                }
            })
            .collect();
        let plne_a = bajt(sila);
        // k-krát zmiešanie s čiernou pri pokrytí 1 (k = 1 … n) – pre každú hodnotu kanála (kanály sú nezávislé)
        let mut tabulky = vec![[0u8; 256]; n];
        for c in 0..256usize {
            let mut v = c as Farba;
            for t in tabulky.iter_mut() {
                v = zmiesaj(v, 0x000000, plne_a) & 0xFF;
                t[c] = v as u8;
            }
        }
        let tabulka = tabulky[n - 1];
        let podla_tabulky = |b: &mut Farba, t: &[u8; 256]| {
            let p = *b;
            *b = (t[(p >> 16 & 0xFF) as usize] as Farba) << 16
                | (t[(p >> 8 & 0xFF) as usize] as Farba) << 8
                | t[(p & 0xFF) as usize] as Farba;
        };
        let ya = vrstvy.iter().map(|v| v.ya).min().unwrap_or(0);
        let yb = vrstvy.iter().map(|v| v.yb).max().unwrap_or(0);
        let sirka = self.p.sirka;
        // pre vrstvu v riadku: kreslí, plný úsek [vl, vp), krytie okrajových bodov + 1 (0 = bod sa nemení) –
        // zľava od `xa`, sprava od `xb − 1`
        let mut usek = vec![(false, 0i32, 0i32); n];
        let mut lave: Vec<Vec<u16>> = vec![Vec::new(); n];
        let mut prave: Vec<Vec<u16>> = vec![Vec::new(); n];
        // riadok pri rovnom boku vrstvy (|dy| ≤ hy − r, polomer aspoň 0,5): krytie bodu závisí len od stĺpca –
        // `zaobleny` je tam qx − r (qx > 0) alebo ≤ −r (krytie 1) – okraje a plný úsek sú v celom rovnom pásme tie
        // isté; spočítajú sa v jeho prvom riadku (rovné riadky idú za sebou)
        let mut rovne_platne = vec![false; n];
        for py in ya..yb {
            let by = py as f32 + 0.5;
            let mut vsetky = true;
            for (i, v) in vrstvy.iter().enumerate() {
                let kresli = py >= v.ya && py < v.yb && v.xa < v.xb;
                usek[i].0 = kresli;
                if !kresli {
                    vsetky = false;
                    continue;
                }
                let rovny = v.r >= 0.5 && (by - v.cy).abs() - (v.hy - v.r) <= 0.0;
                if rovny && rovne_platne[i] {
                    continue;
                }
                rovne_platne[i] = rovny;
                let krytie = |px: i32| -> Option<u16> {
                    let k =
                        (0.5 - zaobleny(px as f32 + 0.5 - v.cx, by - v.cy, v.hx, v.hy, v.r)).clamp(0.0, 1.0);
                    if k >= 1.0 {
                        None
                    } else if k > 0.0 {
                        Some(bajt(k * sila) as u16 + 1)
                    } else {
                        Some(0)
                    }
                };
                let (l, p) = (&mut lave[i], &mut prave[i]);
                l.clear();
                p.clear();
                // body ďalej ako r + 1,5 od rohu (alebo od rovného boku) majú vzdialenosť od tvaru aspoň 1,5 – krytie
                // 0 bez výpočtu (rezerva 1 bodu na zaokrúhlenie); v riadkoch rohu ich býva veľa
                let qy = (by - v.cy).abs() - (v.hy - v.r);
                let t =
                    if qy > 0.0 { ((v.r + 1.5) * (v.r + 1.5) - qy * qy).max(0.0).sqrt() } else { v.r + 1.5 };
                let (mimo_l, mimo_p) =
                    (v.cx - 0.5 - (v.hx - v.r) - t - 1.0, v.cx - 0.5 + (v.hx - v.r) + t + 1.0);
                let (zac, kon) = if mimo_l.is_finite() && mimo_p.is_finite() {
                    ((mimo_l.floor() as i32 + 1).clamp(v.xa, v.xb), (mimo_p.ceil() as i32).clamp(v.xa, v.xb))
                } else {
                    (v.xa, v.xb)
                };
                l.resize((zac - v.xa) as usize, 0);
                let mut vl = zac;
                while vl < v.xb {
                    match krytie(vl) {
                        Some(a) => l.push(a),
                        None => break,
                    }
                    vl += 1;
                }
                let mut vp = v.xb;
                if kon > vl {
                    p.resize((v.xb - kon) as usize, 0);
                    vp = kon;
                }
                while vp > vl {
                    match krytie(vp - 1) {
                        Some(a) => p.push(a),
                        None => break,
                    }
                    vp -= 1;
                }
                usek[i].1 = vl;
                usek[i].2 = vp;
            }
            // spoločný plný úsek (len keď v riadku kreslia všetky vrstvy)
            let (cl, cp) = if vsetky {
                (usek.iter().map(|u| u.1).max().unwrap_or(0), usek.iter().map(|u| u.2).min().unwrap_or(0))
            } else {
                (0, 0)
            };
            let spolocny = cl < cp;
            let riadok = &mut self.p.body[py as usize * sirka..(py as usize + 1) * sirka];
            let zmiesaj_kryt = |b: &mut Farba, a: u16| {
                if a > 0 {
                    *b = zmiesaj(*b, 0x000000, (a - 1) as u8);
                }
            };
            // vrstvy sú sústredné (väčšia pod menšou): keď v riadku plné úseky vrstiev v poradí kreslenia len zužujú
            // (vl neklesá, vp nerastie), bod v páse plných úsekov je plný v prvých k vrstvách a v ďalších nanajvýš
            // na okraji – k zmiešaní naraz tabuľkou, potom okraje vrstiev v poradí (pre každý bod to isté poradie
            // operácií ako vrstva po vrstve)
            let zuzuje = spolocny && usek.windows(2).all(|d| d[0].1 <= d[1].1 && d[0].2 >= d[1].2);
            if zuzuje {
                for j in 0..n {
                    let (l0, l1) = (usek[j].1, if j + 1 < n { usek[j + 1].1 } else { cl });
                    for b in &mut riadok[l0 as usize..l1 as usize] {
                        podla_tabulky(b, &tabulky[j]);
                    }
                    let (p0, p1) = (if j + 1 < n { usek[j + 1].2 } else { cp }, usek[j].2);
                    for b in &mut riadok[p0 as usize..p1 as usize] {
                        podla_tabulky(b, &tabulky[j]);
                    }
                }
                for b in &mut riadok[cl as usize..cp as usize] {
                    podla_tabulky(b, &tabulka);
                }
                for (i, v) in vrstvy.iter().enumerate() {
                    let (_, vl, vp) = usek[i];
                    for (b, &a) in riadok[v.xa as usize..vl as usize].iter_mut().zip(&lave[i]) {
                        zmiesaj_kryt(b, a);
                    }
                    for (b, &a) in riadok[vp as usize..v.xb as usize].iter_mut().rev().zip(&prave[i]) {
                        zmiesaj_kryt(b, a);
                    }
                }
                continue;
            }
            for (i, v) in vrstvy.iter().enumerate() {
                let (kresli, vl, vp) = usek[i];
                if !kresli {
                    continue;
                }
                for (b, &a) in riadok[v.xa as usize..vl as usize].iter_mut().zip(&lave[i]) {
                    zmiesaj_kryt(b, a);
                }
                if spolocny {
                    zmiesaj_usek(&mut riadok[vl as usize..cl as usize], 0x000000, plne_a);
                    zmiesaj_usek(&mut riadok[cp as usize..vp as usize], 0x000000, plne_a);
                } else {
                    zmiesaj_usek(&mut riadok[vl as usize..vp as usize], 0x000000, plne_a);
                }
                for (b, &a) in riadok[vp as usize..v.xb as usize].iter_mut().rev().zip(&prave[i]) {
                    zmiesaj_kryt(b, a);
                }
            }
            if spolocny {
                for b in &mut riadok[cl as usize..cp as usize] {
                    let p = *b;
                    *b = (tabulka[(p >> 16 & 0xFF) as usize] as Farba) << 16
                        | (tabulka[(p >> 8 & 0xFF) as usize] as Farba) << 8
                        | tabulka[(p & 0xFF) as usize] as Farba;
                }
            }
        }
    }

    /// Ako [`Kreslic::tvar`] pre tvar, ktorého vzdialenosť `d` je v každom riadku najprv nerastúca a potom
    /// neklesajúca (zaoblený obdĺžnik – [`zaobleny`] neklesá s |dx| a |dx| bodu je v riadku „V“): plne pokryté body
    /// (vzdialenosť ≤ −0,5, pokrytie 1) sú v riadku jeden súvislý úsek. Body sa počítajú z oboch strán po prvý plný
    /// bod (každý bod mimo úseku raz, ako doteraz) a úsek sa vyplní naraz – aj v kruhu a pilulke, kde kríž
    /// [`vnutro_zaobleneho`] nič nenájde. Bod po bode rovnaké ako [`Kreslic::tvar`] (plný bod tam dostal
    /// `bajt(1 · a)` = `bajt(a)`).
    #[allow(clippy::too_many_arguments)]
    fn tvar_v(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, f: Farba, a: f32, d: impl Fn(f32, f32) -> f32) {
        let (ox0, oy0, ox1, oy1) = self.hranice();
        let plne_a = bajt(a);
        let (xa, xb) = ((x0.floor() as i32 - 1).max(ox0), ((x1.ceil() as i32) + 1).min(ox1));
        if xa >= xb {
            return;
        }
        let sirka = self.p.sirka;
        for y in (y0.floor() as i32 - 1).max(oy0)..((y1.ceil() as i32) + 1).min(oy1) {
            let by = y as f32 + 0.5;
            let riadok = &mut self.p.body[y as usize * sirka..(y as usize + 1) * sirka];
            // bod mimo úseku zmieša, plný bod ukončí hľadanie z tejto strany
            let mut okraj = |x: i32| -> bool {
                let k = (0.5 - d(x as f32 + 0.5, by)).clamp(0.0, 1.0);
                if k >= 1.0 {
                    return true;
                }
                if k > 0.0 {
                    let i = x as usize;
                    riadok[i] = zmiesaj(riadok[i], f, bajt(k * a));
                }
                false
            };
            let (vl, vp) = plny_usek(xa, xb, &mut okraj);
            zmiesaj_usek(&mut riadok[vl as usize..vp as usize], f, plne_a);
        }
    }

    /// Zaoblený obdĺžnik s plynulým prechodom farby uhlopriečne z ľavého horného rohu (`f1`) do pravého dolného
    /// (`f2`) – podklad ikon aplikácií a dlaždíc.
    #[allow(clippy::too_many_arguments)]
    pub fn obdlznik_s_prechodom(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, f1: Farba, f2: Farba) {
        let m = self.mierka;
        let (x, y, w, h, r) = (x * m, y * m, w * m, h * m, r * m);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let r = r.min(hx).min(hy);
        let (ox0, oy0, sw, sh) = self.hranice();
        let sirka = self.p.sirka;
        let (xa, xb) = ((x.floor() as i32 - 1).max(ox0), ((x + w).ceil() as i32 + 1).min(sw));
        if xa >= xb {
            return;
        }
        // farby prechodu pre 256 pomerov a podiel stĺpca `(bx − x) / w` raz pre stĺpec – tie isté výpočty ako
        // v každom bode (`zmiesaj(f1, f2, bajt(t · 255))`, t z podielu stĺpca a riadka)
        let farby: Vec<Farba> = (0..=255u8).map(|a| zmiesaj(f1, f2, a)).collect();
        let stlpce: Vec<f32> = (xa..xb).map(|px| (px as f32 + 0.5 - x) / w).collect();
        // po úsekoch len pri širokom prechode (pozadie obrazovky): priemerný úsek rovnakej farby má ≈ w / 128 bodov –
        // pri úzkom (dlaždice, ikony) by hľadanie koncov úsekov stálo viac ako výpočet každého bodu
        let rastuce = w >= 1024.0 && stlpce.windows(2).all(|d| d[0] <= d[1]);
        let mut dlzka = 1i32;
        let mut indexy: Vec<u8> = Vec::with_capacity(stlpce.len());
        for py in (y.floor() as i32 - 1).max(oy0)..((y + h).ceil() as i32 + 1).min(sh) {
            let by = py as f32 + 0.5;
            let riadok = &mut self.p.body[py as usize * sirka..(py as usize + 1) * sirka];
            let podiel_riadka = (by - y) / h;
            let farba = |px: i32| {
                farby[bajt(((stlpce[(px - xa) as usize] + podiel_riadka) / 2.0).clamp(0.0, 1.0) * 255.0)
                    as usize]
            };
            // ako `Kreslic::tvar_v`: body mimo plného úseku z oboch strán; plný bod (krytie 1) je
            // `zmiesaj(b, farba, 255)` = farba – bez vzdialenosti
            let mut okraj = |px: i32| -> bool {
                let bx = px as f32 + 0.5;
                let k = (0.5 - zaobleny(bx - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0);
                if k >= 1.0 {
                    return true;
                }
                if k > 0.0 {
                    let i = px as usize;
                    riadok[i] = zmiesaj(riadok[i], farba(px), bajt(k * 255.0));
                }
                false
            };
            let (vl, vp) = plny_usek(xa, xb, &mut okraj);
            if !rastuce {
                // indexy farieb najprv v súvislom poli (počítanie v plávajúcej čiarke ide vektorovo), potom tabuľka
                indexy.clear();
                indexy.extend(
                    stlpce[(vl - xa) as usize..(vp - xa) as usize]
                        .iter()
                        .map(|&s| bajt(((s + podiel_riadka) / 2.0).clamp(0.0, 1.0) * 255.0)),
                );
                for (b, &i) in riadok[vl as usize..vp as usize].iter_mut().zip(&indexy) {
                    *b = farby[i as usize];
                }
                continue;
            }
            // podiely stĺpcov rastú → index farby v riadku neklesá (všetky kroky výpočtu sú monotónne) – vnútro po
            // úsekoch rovnakej farby; koniec úseku sa hľadá pri dĺžke predošlého úseku, inak delením intervalu
            let index =
                |px: i32| bajt(((stlpce[(px - xa) as usize] + podiel_riadka) / 2.0).clamp(0.0, 1.0) * 255.0);
            let mut px = vl;
            while px < vp {
                let i0 = index(px);
                // index(lo) = i0; hi = vp alebo index(hi) ≠ i0
                let (mut lo, mut hi) = (px, vp);
                let g = px + dlzka;
                if g < vp {
                    if index(g) != i0 {
                        hi = g;
                        if g - 1 > lo {
                            if index(g - 1) == i0 {
                                lo = g - 1;
                            } else {
                                hi = g - 1;
                            }
                        }
                    } else {
                        lo = g;
                        let mut krok = 1;
                        loop {
                            let q = lo + krok;
                            if q >= vp {
                                break;
                            }
                            if index(q) != i0 {
                                hi = q;
                                break;
                            }
                            lo = q;
                            krok = (krok * 2).min(dlzka.max(1) * 4);
                        }
                    }
                }
                while hi - lo > 1 {
                    let stred = lo + (hi - lo) / 2;
                    if index(stred) == i0 {
                        lo = stred;
                    } else {
                        hi = stred;
                    }
                }
                riadok[px as usize..hi as usize].fill(farby[i0 as usize]);
                dlzka = hi - px;
                px = hi;
            }
        }
    }

    /// Mäkký vrhnutý tieň **len mimo** zaobleného obdĺžnika (pod polopriehľadným panelom by tieň zašpinil sklo):
    /// tvar posunutý o `posun_y` nadol, tieň slabne na dĺžke `rozsah`; `sila` = krytie čiernej pri tvare. Svetlo
    /// zhora – rovnaké ako pri ikonách. V programe sa vykreslí raz (chladný systém).
    #[allow(clippy::too_many_arguments)]
    pub fn tien_mimo(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, posun_y: f32, rozsah: f32, sila: u8) {
        let m = self.mierka;
        let (x, y, w, h, r, dy, roz) = (x * m, y * m, w * m, h * m, r * m, posun_y * m, rozsah * m);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let r = r.min(hx).min(hy);
        let (ox0, oy0, sw, sh) = self.hranice();
        // H27: vnútro tvaru tieň nemá – vzdialenosť sa tam nepočíta
        let vnutri = vnutro_zaobleneho(cx, cy, hx, hy, r);
        // krytie čiernou v bode (None = bod sa nemení)
        let krytie = |bx: f32, by: f32| -> Option<u8> {
            if vnutri(bx, by) {
                return None;
            }
            let mimo = (zaobleny(bx - cx, by - cy, hx, hy, r) + 0.5).clamp(0.0, 1.0);
            if mimo <= 0.0 {
                return None;
            }
            let d = zaobleny(bx - cx, by - cy - dy, hx, hy, r);
            let v = if d <= 0.0 { 1.0 } else { (1.0 - d / roz).max(0.0).powi(2) };
            let a = bajt(sila as f32 * v * mimo);
            (a > 0).then_some(a)
        };
        let (xa, xb) = (((x - roz).floor() as i32).max(ox0), ((x + w + roz).ceil() as i32).min(sw));
        if xa >= xb {
            return;
        }
        // stĺpce rovnej časti (|dx| ≤ hx − r, teda qx ≤ 0 v `zaobleny`) – súvislý úsek [rl, rp)
        let rovny = |px: i32| (px as f32 + 0.5 - cx).abs() - (hx - r) <= 0.0;
        let rl = (xa..xb).find(|&px| rovny(px)).unwrap_or(xb);
        let rp = (rl..xb).find(|&px| !rovny(px)).unwrap_or(xb);
        let sirka = self.p.sirka;
        for py in ((y - roz).floor() as i32).max(oy0)..((y + h + dy + roz).ceil() as i32).min(sh) {
            let by = py as f32 + 0.5;
            let riadok = &mut self.p.body[py as usize * sirka..(py as usize + 1) * sirka];
            // riadok nad alebo pod rovnou časťou (qy > 0): v rovných stĺpcoch je vzdialenosť qy − r a posunutá
            // vzdialenosť qy' − r alebo ≤ 0 (v = 1) – krytie je v celom úseku to isté; zmieša sa naraz
            let nad_pod = (by - cy).abs() - (hy - r) > 0.0;
            if !nad_pod {
                // riadok pri boku tvaru: vnútro (kríž `vnutri`) je v riadku jeden súvislý úsek bez tieňa – nájde
                // sa z oboch strán a preskočí; krytie sa počíta len vľavo a vpravo od neho
                let mut vl = xa;
                while vl < xb && !vnutri(vl as f32 + 0.5, by) {
                    vl += 1;
                }
                let mut vp = xb;
                while vp > vl && !vnutri((vp - 1) as f32 + 0.5, by) {
                    vp -= 1;
                }
                for px in (xa..vl).chain(vp..xb) {
                    if let Some(a) = krytie(px as f32 + 0.5, by) {
                        let i = px as usize;
                        riadok[i] = zmiesaj(riadok[i], 0x000000, a);
                    }
                }
                continue;
            }
            if rl < rp
                && let Some(a) = krytie(rl as f32 + 0.5, by)
            {
                zmiesaj_usek(&mut riadok[rl as usize..rp as usize], 0x000000, a);
            }
            for px in (xa..rl).chain(rp..xb) {
                if let Some(a) = krytie(px as f32 + 0.5, by) {
                    let i = px as usize;
                    riadok[i] = zmiesaj(riadok[i], 0x000000, a);
                }
            }
        }
    }

    /// Tenký svetlý lem na vnútornom okraji zaobleného obdĺžnika, ktorý zhora slabne do stratena – svetlo dopadá
    /// zhora (hĺbka len tieňovaním, bez 3D modelu). `a_hore` = krytie pri hornom okraji.
    #[allow(clippy::too_many_arguments)]
    pub fn lem_svetla(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, hrubka: f32, f: Farba, a_hore: u8) {
        let m = self.mierka;
        let (x, y, w, h, r, t) = (x * m, y * m, w * m, h * m, r * m, hrubka * m);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let r = r.min(hx).min(hy);
        let (ox0, oy0, sw, sh) = self.hranice();
        // H120 (bod 24 – lem bol ~13 % kreslenia zoznamu staníc): vnútro ďalej ako t + 1 bod od hrany má krytie 0
        // (|d + t/2| − t/2 ≥ 1) – vzdialenosť (hypot) sa tam nepočíta; bod po bode rovnako
        let diera = vnutro_s_okrajom(cx, cy, hx, hy, r, t + 1.0);
        let (px0, px1) = ((x.floor() as i32).max(ox0), ((x + w).ceil() as i32).min(sw));
        for py in (y.floor() as i32).max(oy0)..((y + h * 0.6).ceil() as i32).min(sh) {
            let v = ((py as f32 + 0.5 - y) / (h * 0.6)).clamp(0.0, 1.0);
            let a = a_hore as f32 * (1.0 - v) * (1.0 - v);
            if a <= 0.0 {
                continue;
            }
            let mut bod = |px: i32| {
                let d = zaobleny(px as f32 + 0.5 - cx, py as f32 + 0.5 - cy, hx, hy, r);
                let k = (0.5 - ((d + t / 2.0).abs() - t / 2.0)).clamp(0.0, 1.0);
                if k > 0.0 {
                    let i = py as usize * self.p.sirka + px as usize;
                    self.p.body[i] = zmiesaj(self.p.body[i], f, bajt(k * a));
                }
            };
            // diera je v riadku jeden súvislý úsek: zľava po ňu, sprava po ňu – vnútro sa ani neprechádza
            let mut px = px0;
            while px < px1 && !diera(px as f32 + 0.5, py as f32 + 0.5) {
                bod(px);
                px += 1;
            }
            let mut q = px1 - 1;
            while q > px && !diera(q as f32 + 0.5, py as f32 + 0.5) {
                bod(q);
                q -= 1;
            }
        }
    }

    /// Obrys zaobleného obdĺžnika hrúbky `hrubka` (stred čiary na hrane).
    #[allow(clippy::too_many_arguments)]
    pub fn ram(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, hrubka: f32, f: Farba) {
        let m = self.mierka;
        let (x, y, w, h, r, t) = (x * m, y * m, w * m, h * m, r * m, hrubka * m);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let r = r.min(hx).min(hy);
        // H87: vnútro rámu ďalej ako t/2 + 1 bod od hrany sa nepočíta – krytie je tam 0 (rám zamerania okolo riadku
        // či dlaždice počítal vzdialenosť pre každý bod celej plochy)
        let diera = vnutro_s_okrajom(cx, cy, hx, hy, r, t / 2.0 + 1.0);
        self.tvar_s_dierou(
            x - t,
            y - t,
            x + w + t,
            y + h + t,
            f,
            255.0,
            |px, py| zaobleny(px - cx, py - cy, hx, hy, r).abs() - t / 2.0,
            diera,
        );
    }

    /// Obrys vnútri obdĺžnika (celá hrúbka dnu) – okraj poľa, rámik vybranej dlaždice.
    #[allow(clippy::too_many_arguments)]
    pub fn ram_dnu(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, hrubka: f32, f: Farba) {
        let t = hrubka / 2.0;
        self.ram(x + t, y + t, w - hrubka, h - hrubka, (r - t).max(0.0), hrubka, f);
    }

    pub fn kruh(&mut self, cx: f32, cy: f32, r: f32, f: Farba) {
        let m = self.mierka;
        let (cx, cy, r) = (cx * m, cy * m, r * m);
        self.tvar(cx - r, cy - r, cx + r, cy + r, f, 255.0, |x, y| (x - cx).hypot(y - cy) - r);
    }

    /// Úsečka s okrúhlymi koncami.
    pub fn ciara(&mut self, a: (f32, f32), b: (f32, f32), hrubka: f32, f: Farba) {
        let m = self.mierka;
        self.ciara_px((a.0 * m, a.1 * m), (b.0 * m, b.1 * m), hrubka * m, f);
    }

    ///
    /// Bod po bode rovnaká ako [`Kreslic::ciara_po_bodoch`], ale v každom riadku len v úseku, kde môže byť bod bližšie
    /// ako r + 0,5 k úsečke (s rezervou 1 bodu): časť úsečky do vzdialenosti r + 1,5 zvislo od riadku, rozšírená o tú
    /// istú vzdialenosť do strán. Ostatné body ohraničujúceho obdĺžnika majú krytie 0 (šikmé ihličie vetvičky).
    fn ciara_px(&mut self, a: (f32, f32), b: (f32, f32), hrubka: f32, f: Farba) {
        let r = hrubka / 2.0;
        let (x0, x1) = (a.0.min(b.0) - r, a.0.max(b.0) + r);
        let (y0, y1) = (a.1.min(b.1) - r, a.1.max(b.1) + r);
        let (ox0, oy0, ox1, oy1) = self.hranice();
        let (xa, xb) = ((x0.floor() as i32 - 1).max(ox0), ((x1.ceil() as i32) + 1).min(ox1));
        if xa >= xb {
            return;
        }
        let (vx, vy) = (b.0 - a.0, b.1 - a.1);
        let dlzka2 = (vx * vx + vy * vy).max(1e-6);
        let dosah = r + 1.5;
        let sirka = self.p.sirka;
        for y in (y0.floor() as i32 - 1).max(oy0)..((y1.ceil() as i32) + 1).min(oy1) {
            let by = y as f32 + 0.5;
            // parameter t časti úsečky, ktorá je zvislo do `dosah` od riadku
            let (ta, tb) = if vy.abs() > 1e-6 {
                let (t1, t2) = ((by - dosah - a.1) / vy, (by + dosah - a.1) / vy);
                (t1.min(t2).max(0.0), t1.max(t2).min(1.0))
            } else {
                (0.0, 1.0)
            };
            // aj NaN – po bodoch by krytie NaN nič nenakreslilo
            if ta > tb || ta.is_nan() || tb.is_nan() {
                continue;
            }
            let (sx0, sx1) = (a.0 + vx * ta, a.0 + vx * tb);
            let (lo, hi) = (sx0.min(sx1) - dosah, sx0.max(sx1) + dosah);
            let xl = ((lo - 0.5).floor() as i32 - 1).max(xa);
            let xr = ((hi - 0.5).ceil() as i32 + 2).min(xb);
            let riadok = &mut self.p.body[y as usize * sirka..(y as usize + 1) * sirka];
            for x in xl..xr {
                let bx = x as f32 + 0.5;
                let t = (((bx - a.0) * vx + (by - a.1) * vy) / dlzka2).clamp(0.0, 1.0);
                let d = (bx - a.0 - vx * t).hypot(by - a.1 - vy * t) - r;
                let k = (0.5 - d).clamp(0.0, 1.0);
                if k > 0.0 {
                    let i = x as usize;
                    riadok[i] = zmiesaj(riadok[i], f, bajt(k * 255.0));
                }
            }
        }
    }

    /// Pôvodná úsečka po bodoch celého ohraničujúceho obdĺžnika (vzor pre skúšku).
    #[cfg(test)]
    fn ciara_po_bodoch(&mut self, a: (f32, f32), b: (f32, f32), hrubka: f32, f: Farba) {
        let r = hrubka / 2.0;
        let (x0, x1) = (a.0.min(b.0) - r, a.0.max(b.0) + r);
        let (y0, y1) = (a.1.min(b.1) - r, a.1.max(b.1) + r);
        self.tvar(x0, y0, x1, y1, f, 255.0, |x, y| {
            let (vx, vy) = (b.0 - a.0, b.1 - a.1);
            let t = (((x - a.0) * vx + (y - a.1) * vy) / (vx * vx + vy * vy).max(1e-6)).clamp(0.0, 1.0);
            (x - a.0 - vx * t).hypot(y - a.1 - vy * t) - r
        });
    }

    /// Vyplnený mnohouholník (body v bodoch) s vyhladeným okrajom – znak, tvary návrhu.
    pub fn mnohouholnik(&mut self, body: &[(f32, f32)], f: Farba) {
        let m = self.mierka;
        let b: Vec<(f32, f32)> = body.iter().map(|p| (p.0 * m, p.1 * m)).collect();
        self.mnohouholnik_px(&b, f);
    }

    /// Vyplnený mnohouholník (body v obrazových bodoch) s vyhladeným okrajom.
    ///
    /// Bod po bode rovnaký ako [`Kreslic::mnohouholnik_po_bodoch`], ale po riadkoch: priesečníky riadku s hranami
    /// (párnosť – vnútri / mimo) sa spočítajú raz za riadok tým istým vzorcom a vzdialenosť sa počíta len pri bodoch
    /// bližších ako 1 bod k niektorej hrane blízko riadku – len tie môžu mať krytie medzi 0 a 1 (ostatné hrany sú
    /// ďalej ako 1 bod, ich vzdialenosť minimum pod 0,5 nezmení). Ostatné body sú celé mimo, alebo celé vnútri
    /// (vyplnia sa po úsekoch naraz). Ozdoby ročných období a znak ORCHIDEA (H201) – chladný systém.
    fn mnohouholnik_px(&mut self, body: &[(f32, f32)], f: Farba) {
        let x0 = body.iter().map(|b| b.0).fold(f32::MAX, f32::min);
        let x1 = body.iter().map(|b| b.0).fold(f32::MIN, f32::max);
        let y0 = body.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        let y1 = body.iter().map(|b| b.1).fold(f32::MIN, f32::max);
        let (ox0, oy0, ox1, oy1) = self.hranice();
        let (xa, xb) = ((x0.floor() as i32 - 1).max(ox0), ((x1.ceil() as i32) + 1).min(ox1));
        if xa >= xb {
            return;
        }
        // hrany v tom istom poradí ako pri výpočte po bodoch: (a, b, v, |v|² obmedzené, y min, y max, x min, x max)
        struct Hrana {
            a: (f32, f32),
            b: (f32, f32),
            v: (f32, f32),
            dlzka2: f32,
            y: (f32, f32),
            x: (f32, f32),
        }
        let mut hrany = Vec::with_capacity(body.len());
        let mut j = body.len() - 1;
        for i in 0..body.len() {
            let (a, b) = (body[j], body[i]);
            let v = (b.0 - a.0, b.1 - a.1);
            hrany.push(Hrana {
                a,
                b,
                v,
                dlzka2: (v.0 * v.0 + v.1 * v.1).max(1e-6),
                y: (a.1.min(b.1), a.1.max(b.1)),
                x: (a.0.min(b.0), a.0.max(b.0)),
            });
            j = i;
        }
        let sirka = self.p.sirka;
        let mut blizke: Vec<usize> = Vec::new();
        let mut okna: Vec<(i32, i32)> = Vec::new();
        let mut priesecniky: Vec<f32> = Vec::new();
        for y in (y0.floor() as i32 - 1).max(oy0)..((y1.ceil() as i32) + 1).min(oy1) {
            let by = y as f32 + 0.5;
            blizke.clear();
            okna.clear();
            priesecniky.clear();
            for (i, h) in hrany.iter().enumerate() {
                let (a, b) = (h.a, h.b);
                if (b.1 > by) != (a.1 > by) {
                    // NaN by po bodoch nikdy neprepol párnosť (x < NaN neplatí) – vynechá sa
                    let xc = (a.0 - b.0) * (by - b.1) / (a.1 - b.1) + b.0;
                    if !xc.is_nan() {
                        priesecniky.push(xc);
                    }
                }
                // hrana ďalej ako 1 bod od riadku: vzdialenosť každého bodu riadku k nej je viac ako 1
                if h.y.0 - 1.0 <= by && by <= h.y.1 + 1.0 {
                    blizke.push(i);
                    // body, ktorých stred je do 1 bodu od rozsahu hrany v x (s rezervou jedného bodu)
                    okna.push(((h.x.0 - 1.0).floor() as i32 - 1, (h.x.1 + 1.0).ceil() as i32 + 1));
                }
            }
            priesecniky.sort_unstable_by(f32::total_cmp);
            okna.sort_unstable();
            let riadok = &mut self.p.body[y as usize * sirka..(y as usize + 1) * sirka];
            // p = počet priesečníkov ≤ stred bodu; bod je vnútri, keď je počet priesečníkov vpravo od neho nepárny
            let mut p = 0;
            let mut w = 0;
            let mut x = xa;
            while x < xb {
                while w < okna.len() && okna[w].1 <= x {
                    w += 1;
                }
                // úsek bez okna: [x, koniec) – vnútri alebo mimo celý (priesečníky ležia v oknách svojich hrán)
                let koniec = if w < okna.len() { okna[w].0.max(x).min(xb) } else { xb };
                if koniec > x {
                    let bx = x as f32 + 0.5;
                    while p < priesecniky.len() && priesecniky[p] <= bx {
                        p += 1;
                    }
                    if (priesecniky.len() - p) % 2 == 1 {
                        zmiesaj_usek(&mut riadok[x as usize..koniec as usize], f, 255);
                    }
                    x = koniec;
                    continue;
                }
                // body v okne (okná sa môžu prekrývať – koniec spojeného okna)
                let mut koniec = okna[w].1.min(xb);
                let mut k = w + 1;
                while k < okna.len() && okna[k].0 <= koniec {
                    koniec = koniec.max(okna[k].1.min(xb));
                    k += 1;
                }
                while x < koniec {
                    let bx = x as f32 + 0.5;
                    while p < priesecniky.len() && priesecniky[p] <= bx {
                        p += 1;
                    }
                    let vnutri = (priesecniky.len() - p) % 2 == 1;
                    let mut d = f32::MAX;
                    for &i in &blizke {
                        let h = &hrany[i];
                        let (a, (vx, vy)) = (h.a, h.v);
                        let t = (((bx - a.0) * vx + (by - a.1) * vy) / h.dlzka2).clamp(0.0, 1.0);
                        d = d.min((bx - a.0 - vx * t).hypot(by - a.1 - vy * t));
                    }
                    let d = if vnutri { -d } else { d };
                    let kryt = (0.5 - d).clamp(0.0, 1.0);
                    if kryt > 0.0 {
                        let i = x as usize;
                        riadok[i] = zmiesaj(riadok[i], f, bajt(kryt * 255.0));
                    }
                    x += 1;
                }
            }
        }
    }

    /// Pôvodný výpočet mnohouholníka bod po bode (vzor pre skúšku).
    #[cfg(test)]
    fn mnohouholnik_po_bodoch(&mut self, body: &[(f32, f32)], f: Farba) {
        let x0 = body.iter().map(|b| b.0).fold(f32::MAX, f32::min);
        let x1 = body.iter().map(|b| b.0).fold(f32::MIN, f32::max);
        let y0 = body.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        let y1 = body.iter().map(|b| b.1).fold(f32::MIN, f32::max);
        self.tvar(x0, y0, x1, y1, f, 255.0, |x, y| {
            let mut vnutri = false;
            let mut d = f32::MAX;
            let mut j = body.len() - 1;
            for i in 0..body.len() {
                let (a, b) = (body[j], body[i]);
                if (b.1 > y) != (a.1 > y) && x < (a.0 - b.0) * (y - b.1) / (a.1 - b.1) + b.0 {
                    vnutri = !vnutri;
                }
                let (vx, vy) = (b.0 - a.0, b.1 - a.1);
                let t = (((x - a.0) * vx + (y - a.1) * vy) / (vx * vx + vy * vy).max(1e-6)).clamp(0.0, 1.0);
                d = d.min((x - a.0 - vx * t).hypot(y - a.1 - vy * t));
                j = i;
            }
            if vnutri { -d } else { d }
        });
    }

    /// Mäkký tieň pod plávajúcim prvkom (sila = krytie jednej vrstvy, 0 = bez tieňa).
    ///
    /// Vrstvy sú zaoblené obdĺžniky do seba (každý väčší je rovnomerne rozšírený menší). Body, ktoré celé pokryje
    /// aj najmenšia vrstva (s rezervou 1 obrazového bodu), pokryjú všetky – ich `n` zmiešaní s čiernou s krytím `sila`
    /// dá tabuľka pre jeden kanál naraz; vzdialenosť od tvaru sa počíta len pri okraji. Výsledok je bod po bode
    /// rovnaký ako `n` volaní [`Kreslic::obdlznik_a`] (H27 – okno počasia sa na RPi 400 kreslilo ~3 s).
    #[allow(clippy::too_many_arguments)]
    pub fn tien(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, rozsah: f32, sila: u8) {
        if sila == 0 {
            return;
        }
        let n = (rozsah as usize).max(1);
        let m = self.mierka;
        // vrstva `i` v obrazových bodoch – rovnaké výpočty ako `obdlznik_a`
        let vrstva = |i: usize| {
            let s = rozsah - i as f32;
            let (x, y, w, h, r) =
                ((x - s) * m, (y - s + rozsah / 2.0) * m, (w + 2.0 * s) * m, (h + 2.0 * s) * m, (r + s) * m);
            let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            (x, y, w, h, cx, cy, hx, hy, r.min(hx).min(hy))
        };
        // vnútro najmenšej vrstvy: kríž (pás bez rohov vodorovne a zvislo), od okraja aspoň 1 obrazový bod
        let (_, _, _, _, icx, icy, ihx, ihy, ir) = vrstva(n - 1);
        let vnutri = vnutro_zaobleneho(icx, icy, ihx, ihy, ir);
        let mut tabulka = [0u8; 256];
        for (c, t) in tabulka.iter_mut().enumerate() {
            let mut v = c as Farba;
            for _ in 0..n {
                v = zmiesaj(v, 0x000000, sila) & 0xFF;
            }
            *t = v as u8;
        }
        let (ox0, oy0, sw, sh) = self.hranice();
        // vnútro v riadku `by` medzi `a` a `b` (vrátane – kríž je v riadku jeden súvislý úsek, `vnutri` je prah na
        // |dx|): bod najbližšie stredu, odtiaľ delením intervalu k okrajom – bod po bode to isté ako `vnutri` v
        // každom bode
        let usek_vnutra = |a: i32, b: i32, by: f32| -> (i32, i32) {
            if a >= b {
                return (a, a);
            }
            let v = |px: i32| vnutri(px as f32 + 0.5, by);
            let m0 = (icx - 0.5).floor() as i32;
            let m = if v(m0) {
                m0
            } else if v(m0 + 1) {
                m0 + 1
            } else {
                return (a, a);
            };
            // prvý bod s `v` v [lo, hi) pri neklesajúcom `v` (false … true)
            let prvy_true = |mut lo: i32, mut hi: i32| {
                while lo < hi {
                    let s = lo + (hi - lo) / 2;
                    if v(s) { hi = s } else { lo = s + 1 }
                }
                lo
            };
            // prvý bod bez `v` v [lo, hi) pri nerastúcom `v` (true … false)
            let prvy_false = |mut lo: i32, mut hi: i32| {
                while lo < hi {
                    let s = lo + (hi - lo) / 2;
                    if v(s) { lo = s + 1 } else { hi = s }
                }
                lo
            };
            if m < a {
                (a, prvy_false(a, b))
            } else if m >= b {
                (prvy_true(a, b), b)
            } else {
                (prvy_true(a, m), prvy_false(m + 1, b))
            }
        };
        if ihx >= 1.0 && ihy >= 1.0 {
            let (sa, sb) = (((icx - ihx).floor() as i32).max(ox0), ((icx + ihx).ceil() as i32).min(sw));
            for py in ((icy - ihy).floor() as i32).max(oy0)..((icy + ihy).ceil() as i32).min(sh) {
                let (l, p) = usek_vnutra(sa, sb, py as f32 + 0.5);
                let i = py as usize * self.p.sirka;
                for b in &mut self.p.body[i + l as usize..i + p as usize] {
                    let c = *b;
                    let t = |s: u32| (tabulka[((c >> s) & 0xFF) as usize] as Farba) << s;
                    *b = t(16) | t(8) | t(0);
                }
            }
        }
        // okraj: bod po bode všetky vrstvy od najväčšej; keď bod menšiu vrstvu nepokrýva, nepokrýva ani menšie
        // (každá je o celý bod menšia) – ďalej sa nepočíta.
        //
        // Rýchlo a bod po bode rovnako (blok 56): v stĺpcoch, kde je bod pre **každú** vrstvu vodorovne v rovnom úseku
        // (`qx ≤ 0`), závisí výsledok len od riadka – postupnosť krytí sa vypočíta raz na riadok; v riadkoch, kde je
        // zvisle v rovnom úseku (`qy ≤ 0`), len od stĺpca. Bod po bode sa počítajú len rohy. (Pri `qx ≤ 0` je
        // vzdialenosť `qy − r` pre `qy > 0`, inak ≤ −r ≤ −1 → krytie 1 – v oboch prípadoch bez `x`.)
        let vrstvy: Vec<_> = (0..n).map(vrstva).collect();
        let (x0, y0, w0, h0, ..) = vrstvy[0];
        let (sw_, sh_) = (sw, sh);
        // orezanie len zúži rozsahy: rovný úsek v nich je podmnožina rovného úseku celého tvaru (každá cesta výpočtu
        // dá ten istý bod)
        let px_od = (x0.floor() as i32 - 1).max(ox0);
        let px_do = (((x0 + w0).ceil() as i32) + 1).min(sw_);
        let py_od = (y0.floor() as i32 - 1).max(oy0);
        let py_do = (((y0 + h0).ceil() as i32) + 1).min(sh_);
        // rozsah celých bodov, kde platí pre všetky vrstvy |b − c| ≤ h − r (b = bod + 0,5)
        let rovny = |od: i32, po: i32, os: usize| -> (i32, i32) {
            let v = |p: i32| {
                vrstvy.iter().all(|&(_, _, _, _, cx, cy, hx, hy, r)| {
                    let (c, h) = if os == 0 { (cx, hx) } else { (cy, hy) };
                    (p as f32 + 0.5 - c).abs() - (h - r) <= 0.0
                })
            };
            let (stred_c, _) = if os == 0 { (vrstvy[0].4, 0) } else { (vrstvy[0].5, 0) };
            let stred = (stred_c.floor() as i32).clamp(od, (po - 1).max(od));
            if !v(stred) {
                return (0, -1);
            }
            let (mut l, mut p) = (stred, stred);
            while l > od && v(l - 1) {
                l -= 1;
            }
            while p + 1 < po && v(p + 1) {
                p += 1;
            }
            (l, p)
        };
        let (rl, rp) = rovny(px_od, px_do, 0);
        let (rh, rd) = rovny(py_od, py_do, 1);
        let krytia = |bx: f32, by: f32, z: &mut Vec<u8>| {
            z.clear();
            for &(_, _, _, _, cx, cy, hx, hy, r) in &vrstvy {
                let k = if vnutro_zaobleneho(cx, cy, hx, hy, r)(bx, by) {
                    1.0
                } else {
                    (0.5 - zaobleny(bx - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0)
                };
                if k <= 0.0 {
                    break;
                }
                z.push(bajt(k * sila as f32));
            }
        };
        let pouzi = |b: Farba, z: &[u8]| z.iter().fold(b, |b, &a| zmiesaj(b, 0x000000, a));
        // postupnosť krytí ako tabuľka pre jeden kanál (zmiesaj s čiernou skladá kanály nezávisle). H120 (bod 24 –
        // tieň zameranej karty bol ~1/3 kroku v zozname staníc): hodnota tabuľky sa počíta až pri prvom použití
        // (pozadie pod tieňom má v riadku či stĺpci málo rôznych hodnôt kanála) – bod po bode rovnako
        const NEPOCITANE: u16 = u16::MAX;
        let podla = |b: Farba, t: &mut [u16; 256], z: &[u8]| {
            let mut k = |s: u32| {
                let c = ((b >> s) & 0xFF) as usize;
                if t[c] == NEPOCITANE {
                    t[c] = z.iter().fold(c as Farba, |c, &a| zmiesaj(c, 0x000000, a) & 0xFF) as u16;
                }
                Farba::from(t[c]) << s
            };
            k(16) | k(8) | k(0)
        };
        let mut stlpce: Vec<Option<([u16; 256], Vec<u8>)>> = vec![None; (px_do - px_od).max(0) as usize];
        let mut riadok = [NEPOCITANE; 256];
        let mut riadok_z: Vec<u8> = Vec::new();
        let mut z: Vec<u8> = Vec::new();
        for py in py_od..py_do {
            let by = py as f32 + 0.5;
            let mut riadok_hotovy = false;
            // vnútro (`vnutri`) sa preskočí naraz – súvislý úsek v riadku
            let (vl, vp) = usek_vnutra(px_od, px_do, by);
            for px in (px_od..vl).chain(vp..px_do) {
                let bx = px as f32 + 0.5;
                let i = py as usize * self.p.sirka + px as usize;
                let b = self.p.body[i];
                self.p.body[i] = if px >= rl && px <= rp {
                    if !riadok_hotovy {
                        krytia(bx, by, &mut riadok_z);
                        riadok = [NEPOCITANE; 256];
                        riadok_hotovy = true;
                    }
                    podla(b, &mut riadok, &riadok_z)
                } else if py >= rh && py <= rd {
                    let s = &mut stlpce[(px - px_od) as usize];
                    let (t, zs) = match s {
                        Some(t) => t,
                        None => {
                            let mut zs = Vec::new();
                            krytia(bx, by, &mut zs);
                            s.insert(([NEPOCITANE; 256], zs))
                        }
                    };
                    podla(b, t, zs)
                } else {
                    krytia(bx, by, &mut z);
                    pouzi(b, &z)
                };
            }
        }
    }

    /// Text na základnej čiare `zakladna`; vráti koniec textu (v bodoch).
    pub fn text(&mut self, t: &str, x: f32, zakladna: f32, rez: Rez, f: Farba) -> f32 {
        if self.merania.is_some() && !t.trim().is_empty() {
            let w = self.sirka(t, rez);
            self.zmeraj(t, false, f, rez.velkost, x, zakladna - rez.velkost, w, rez.velkost);
        }
        self.text_bez_merania(t, x, zakladna, rez, f)
    }

    /// Text šikmým rezom (kurzíva písma STONKA, sklon 12°); posun pera ako pri [`Kreslic::text`].
    pub fn text_kurziva(&mut self, t: &str, x: f32, zakladna: f32, rez: Rez, f: Farba) -> f32 {
        if self.merania.is_some() && !t.trim().is_empty() {
            // skosenie siaha nad výškou veľkého písmena o sklon · veľkosť doprava (medzera na konci ho pokryje)
            let w = self
                .sirka(t, rez)
                .max(self.sirka(t.trim_end(), rez) + orchidea_pismo::SKLON_KURZIVY * rez.velkost);
            self.zmeraj(t, false, f, rez.velkost, x, zakladna - rez.velkost, w, rez.velkost);
        }
        let m = self.mierka;
        let orez = self.hranice();
        let pismo = &self.pismo;
        let sklon = orchidea_pismo::SKLON_KURZIVY;
        let r = (rez.velkost * m, rez.hrubka * m, sklon);
        self.p.text_v_orezi(pismo, t, x * m, zakladna * m, r, f, orez) / m
    }

    fn text_bez_merania(&mut self, t: &str, x: f32, zakladna: f32, rez: Rez, f: Farba) -> f32 {
        let m = self.mierka;
        let orez = self.hranice();
        let pismo = &self.pismo;
        self.p.text_v_orezi(pismo, t, x * m, zakladna * m, (rez.velkost * m, rez.hrubka * m, 0.0), f, orez)
            / m
    }

    /// Šírka textu (v bodoch).
    pub fn sirka(&self, t: &str, rez: Rez) -> f32 {
        self.pismo.sirka(t, rez.velkost * self.mierka, rez.hrubka * self.mierka) / self.mierka
    }

    /// Text zarovnaný vpravo ku `x`.
    pub fn text_vpravo(&mut self, t: &str, x: f32, zakladna: f32, rez: Rez, f: Farba) {
        let w = self.sirka(t, rez);
        self.text(t, x - w, zakladna, rez, f);
    }

    /// Text v strede šírky `w` od `x`.
    pub fn text_v_strede(&mut self, t: &str, x: f32, w: f32, zakladna: f32, rez: Rez, f: Farba) {
        let s = self.sirka(t, rez);
        self.text(t, x + (w - s) / 2.0, zakladna, rez, f);
    }

    /// Šírka jednej číslice pri číslach rovnakej šírky.
    fn sirka_cislice(&self, rez: Rez) -> f32 {
        ('0'..='9')
            .map(|c| self.pismo.posun(c, rez.velkost * self.mierka, rez.hrubka * self.mierka))
            .fold(0.0, f32::max)
            / self.mierka
    }

    /// Šírka textu s **číslicami rovnakej šírky** (hodnoty, časy – pri zmene sa nehýbu).
    pub fn sirka_cisel(&self, t: &str, rez: Rez) -> f32 {
        let c = self.sirka_cislice(rez);
        let s: f32 = t
            .chars()
            .map(|z| {
                if z.is_ascii_digit() {
                    c
                } else {
                    self.pismo.posun(z, rez.velkost * self.mierka, rez.hrubka * self.mierka) / self.mierka
                }
            })
            .sum();
        if t.is_empty() { 0.0 } else { s - 0.14 * rez.velkost }
    }

    /// Text s číslicami rovnakej šírky (každá číslica v strede rovnako širokej bunky); vráti koniec.
    pub fn cisla(&mut self, t: &str, x: f32, zakladna: f32, rez: Rez, f: Farba) -> f32 {
        if self.merania.is_some() && !t.trim().is_empty() {
            let w = self.sirka_cisel(t, rez);
            self.zmeraj(t, false, f, rez.velkost, x, zakladna - rez.velkost, w, rez.velkost);
        }
        let c = self.sirka_cislice(rez);
        let mut pero = x;
        let mut znak = [0u8; 4];
        for z in t.chars() {
            let s = z.encode_utf8(&mut znak);
            let vlastna =
                self.pismo.posun(z, rez.velkost * self.mierka, rez.hrubka * self.mierka) / self.mierka;
            if z.is_ascii_digit() {
                self.text_bez_merania(s, pero + (c - vlastna) / 2.0, zakladna, rez, f);
                pero += c;
            } else {
                self.text_bez_merania(s, pero, zakladna, rez, f);
                pero += vlastna;
            }
        }
        pero
    }

    /// Čísla rovnakej šírky zarovnané vpravo ku `x`.
    pub fn cisla_vpravo(&mut self, t: &str, x: f32, zakladna: f32, rez: Rez, f: Farba) {
        let w = self.sirka_cisel(t, rez);
        self.cisla(t, x - w, zakladna, rez, f);
    }

    /// Ikona veľkosti `s` bodov s ľavým horným rohom v (x, y).
    pub fn ikona(&mut self, ik: Ikona, x: f32, y: f32, s: f32, f: Farba) {
        if self.merania.is_some() {
            // živá plocha ikony: 2,5–17,5 z 20
            let o = s * 2.5 / 20.0;
            self.zmeraj(ik.meno(), true, f, s, x + o, y + o, s - 2.0 * o, s - 2.0 * o);
        }
        let m = self.mierka;
        let k = s / 20.0 * m;
        let h = TAH_IKONY * s / 20.0 * m;
        let (x, y) = (x * m, y * m);
        for tah in ik.tahy() {
            if tah.len() == 2 && (tah[0].0 - tah[1].0).abs() + (tah[0].1 - tah[1].1).abs() < 0.05 {
                // bodka: o niečo väčšia ako ťah, aby sa opticky vyrovnala čiaram
                let (cx, cy) = (x + tah[0].0 * k, y + tah[0].1 * k);
                let r = h * 0.62;
                self.tvar(cx - r, cy - r, cx + r, cy + r, f, 255.0, |px, py| (px - cx).hypot(py - cy) - r);
                continue;
            }
            for w in tah.windows(2) {
                self.ciara_px((x + w[0].0 * k, y + w[0].1 * k), (x + w[1].0 * k, y + w[1].1 * k), h, f);
            }
        }
        if let Some(v) = ik.vypln() {
            let body: Vec<(f32, f32)> = v.iter().map(|b| (x + b.0 * k, y + b.1 * k)).collect();
            self.mnohouholnik_px(&body, f);
        }
    }

    /// Obraz (body 0xRRGGBB, `ow × oh`) zmenšený do obdĺžnika so zaoblenými rohmi `r` (priemer 2 × 2 vzoriek).
    /// **H411:** pomer strán ostáva – iný pomer ako cieľ sa oreže od stredu ([`vyrez_bez_skreslenia`]).
    ///
    /// H36: polohy vzoriek sa počítajú raz pre stĺpec a riadok a vnútro tvaru bez vzdialenosti – tie isté výpočty,
    /// výsledok bod po bode rovnaký (karta Pokračovať kreslí obraz dvakrát – odozva Domova).
    #[allow(clippy::too_many_arguments)]
    pub fn obraz(&mut self, o: &[Farba], ow: usize, oh: usize, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let m = self.mierka;
        let (mut x, mut y, mut w, mut h, r) = (x * m, y * m, w * m, h * m, r * m);
        // H57: takmer celé obrazové body (zaokrúhlenie pri mierke 2/3 – 720p) sa berú ako celé, aby obraz
        // pripravený na rozmer cieľa išiel rýchlou cestou 1 : 1
        let blizko = |a: f32, b: f32| (a - b).abs() < 1e-3;
        if blizko(w, ow as f32) && blizko(h, oh as f32) && blizko(x, x.round()) && blizko(y, y.round()) {
            (x, y, w, h) = (x.round(), y.round(), ow as f32, oh as f32);
        }
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let sirka = self.p.sirka;
        let (ox0, oy0, ox1, oy1) = self.hranice();
        let (ox0, oy0, ox1, oy1) = (ox0 as usize, oy0 as usize, ox1 as usize, oy1 as usize);
        let (px0, px1) = ((x.floor().max(0.0) as usize).max(ox0), ((x + w).ceil() as usize).min(ox1));
        let (py0, py1) = ((y.floor().max(0.0) as usize).max(oy0), ((y + h).ceil() as usize).min(oy1));
        // H411 (vlastník 24. 12.: plagáty stlačené len vodorovne): mierka rovnaká na osi X aj Y – obraz s iným
        // pomerom strán ako cieľ sa oreže od stredu (vyplnenie bez skreslenia, „cover“), nikdy sa nenaťahuje
        let (kx0, ky0, kw, kh) = vyrez_bez_skreslenia(ow, oh, w, h);
        let sx =
            |px: usize, dx: f32| (kx0 + (px as f32 + dx - x) / w * kw).clamp(0.0, ow as f32 - 1.0) as usize;
        let sy =
            |py: usize, dy: f32| (ky0 + (py as f32 + dy - y) / h * kh).clamp(0.0, oh as f32 - 1.0) as usize;
        // 1 : 1 (obraz pripravený na rozmer cieľa, cieľ na celých bodoch): obe vzorky stĺpca aj riadka sú ten istý
        // bod obrazu a priemer `zmiesaj(a, a, 128)` = a – vnútro sa len skopíruje, bod po bode rovnako
        if ow as f32 == w && oh as f32 == h && x.fract() == 0.0 && y.fract() == 0.0 && x >= 0.0 && y >= 0.0 {
            let (ox, oy) = (x as usize, y as usize);
            for py in py0..py1 {
                let riadok = &o[(py - oy) * ow..(py - oy + 1) * ow];
                let by = py as f32 + 0.5;
                let ciel = &mut self.p.body[py * sirka..(py + 1) * sirka];
                // ako `Kreslic::tvar_v`: body mimo plného úseku z oboch strán, úsek sa skopíruje naraz
                let mut okraj = |px: usize| -> bool {
                    let k = (0.5 - zaobleny(px as f32 + 0.5 - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0);
                    if k >= 1.0 {
                        return true;
                    }
                    if k > 0.0 {
                        ciel[px] = zmiesaj(ciel[px], riadok[px - ox], bajt(k * 255.0));
                    }
                    false
                };
                let (vl, vp) = plny_usek(px0, px1, &mut okraj);
                // prázdny úsek (obraz celý mimo orezania) obraz neindexuje – `vl` môže byť za jeho koncom
                if vl < vp {
                    ciel[vl..vp].copy_from_slice(&riadok[vl - ox..vp - ox]);
                }
            }
            return;
        }
        if px0 >= px1 {
            return;
        }
        let stlpce: Vec<(usize, usize)> = (px0..px1).map(|px| (sx(px, 0.25), sx(px, 0.75))).collect();
        // priemer 2 × 2 vzoriek bodu (najprv vodorovne, potom zvisle; `polovica` = `zmiesaj(·, ·, 128)` bez
        // delenia; pri rovnakých riadkoch len vodorovný) po častiach: vodorovný priemer riadka obrazu raz pre riadok obrazu (susedné
        // riadky cieľa často čítajú ten istý), zvislý priemer v súvislom poli – bod po bode tie isté výpočty
        let n = px1 - px0;
        let mut kluce = [usize::MAX; 2];
        let mut vodorovne = [vec![0 as Farba; n], vec![0 as Farba; n]];
        let mut zvisle = vec![0 as Farba; n];
        for py in py0..py1 {
            let (r1, r2) = (sy(py, 0.25) * ow, sy(py, 0.75) * ow);
            let by = py as f32 + 0.5;
            let i1 = vodorovny_priemer(o, ow, &stlpce, r1, r2, &mut kluce, &mut vodorovne);
            let i2 = vodorovny_priemer(o, ow, &stlpce, r2, r1, &mut kluce, &mut vodorovne);
            let vystup: &[Farba] = if r1 == r2 {
                &vodorovne[i1]
            } else {
                for ((z, &a), &b) in zvisle.iter_mut().zip(&vodorovne[i1]).zip(&vodorovne[i2]) {
                    *z = polovica(a, b);
                }
                &zvisle
            };
            let ciel = &mut self.p.body[py * sirka..(py + 1) * sirka];
            // ako `Kreslic::tvar_v`: body mimo plného úseku z oboch strán (krytie < 1), vnútro bez vzdialenosti;
            // plný bod (krytie 1, H120 bez zaokrúhľovania – 255) je `zmiesaj(b, v, 255)` = v
            let mut okraj = |px: usize| -> bool {
                let k = (0.5 - zaobleny(px as f32 + 0.5 - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0);
                if k >= 1.0 {
                    return true;
                }
                if k > 0.0 {
                    ciel[px] = zmiesaj(ciel[px], vystup[px - px0], bajt(k * 255.0));
                }
                false
            };
            let (vl, vp) = plny_usek(px0, px1, &mut okraj);
            if vl < vp {
                ciel[vl..vp].copy_from_slice(&vystup[vl - px0..vp - px0]);
            }
        }
    }

    /// **H170:** obraz s priehľadnosťou – body 0xTTRRGGBB, kde TT je **priehľadnosť** (0 = nepriehľadný bod, ako
    /// v [`Kreslic::obraz`]; 255 = celkom priehľadný) – zmenšený do obdĺžnika so zaoblenými rohmi `r` a zložený na
    /// to, čo je pod ním (priemer 2 × 2 vzoriek, farba vážená krytím). Vlastná ikona dlaždice Domova cez celú
    /// dlaždicu (vlastník 9. 12.): priehľadné časti ikony ukážu pozadie Domova.
    #[allow(clippy::too_many_arguments)]
    pub fn obraz_s_priehladnostou(
        &mut self,
        o: &[Farba],
        ow: usize,
        oh: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    ) {
        if ow == 0 || oh == 0 || o.len() < ow * oh {
            return;
        }
        let m = self.mierka;
        let (x, y, w, h, r) = (x * m, y * m, w * m, h * m, r * m);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let sirka = self.p.sirka;
        let (ox0, oy0, ox1, oy1) = self.hranice();
        let (ox0, oy0, ox1, oy1) = (ox0 as usize, oy0 as usize, ox1 as usize, oy1 as usize);
        let (px0, px1) = ((x.floor().max(0.0) as usize).max(ox0), ((x + w).ceil() as usize).min(ox1));
        let (py0, py1) = ((y.floor().max(0.0) as usize).max(oy0), ((y + h).ceil() as usize).min(oy1));
        let sx =
            |px: usize, dx: f32| ((px as f32 + dx - x) / w * ow as f32).clamp(0.0, ow as f32 - 1.0) as usize;
        let sy =
            |py: usize, dy: f32| ((py as f32 + dy - y) / h * oh as f32).clamp(0.0, oh as f32 - 1.0) as usize;
        let vnutri = vnutro_zaobleneho(cx, cy, hx, hy, r);
        let stlpce: Vec<(usize, usize)> = (px0..px1).map(|px| (sx(px, 0.25), sx(px, 0.75))).collect();
        for py in py0..py1 {
            let (r1, r2) = (sy(py, 0.25) * ow, sy(py, 0.75) * ow);
            for (px, &(s1, s2)) in (px0..px1).zip(&stlpce) {
                let (bx, by) = (px as f32 + 0.5, py as f32 + 0.5);
                let k = if vnutri(bx, by) {
                    1.0
                } else {
                    (0.5 - zaobleny(bx - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0)
                };
                if k <= 0.0 {
                    continue;
                }
                // štyri vzorky: krytie (255 − priehľadnosť) a farba vážená krytím
                let (mut a, mut c) = (0u32, [0u32; 3]);
                for v in [o[r1 + s1], o[r1 + s2], o[r2 + s1], o[r2 + s2]] {
                    let kr = 255 - (v >> 24);
                    a += kr;
                    for (i, z) in c.iter_mut().enumerate() {
                        *z += ((v >> (16 - 8 * i)) & 0xFF) * kr;
                    }
                }
                if a == 0 {
                    continue;
                }
                let f = ((c[0] / a) << 16) | ((c[1] / a) << 8) | (c[2] / a);
                let kr = (k * a as f32 / 4.0).round().clamp(0.0, 255.0) as u8;
                if kr == 0 {
                    continue;
                }
                let i = py * sirka + px;
                self.p.body[i] = zmiesaj(self.p.body[i], f, kr);
            }
        }
    }

    /// Stmaví (alebo zosvetlí) obdĺžnik – clona okolo výberu, popis cez fotku.
    pub fn clona(&mut self, x: f32, y: f32, w: f32, h: f32, f: Farba, a: u8) {
        self.obdlznik_a(x, y, w, h, 0.0, f, a as f32);
    }

    /// Najmenšie krytie clony farby `clona` (0–255), pri ktorom má `popredie` voči **každému** bodu obdĺžnika
    /// (v bodoch) aspoň pomer `pomer_min` podľa WCAG 2.2. Clona pod textom nad obrázkom sa tak dopočíta kódom podľa
    /// skutočného obrázka – plagát, obal či fotka sa menia za behu a pevné krytie by raz nestačilo. Počíta sa len pri
    /// zmene obrázka. Ak nestačí ani plná clona, vráti 255.
    #[allow(clippy::too_many_arguments)]
    pub fn potrebna_clona(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        popredie: Farba,
        clona: Farba,
        pomer_min: f64,
    ) -> u8 {
        let lin: [f64; 256] = std::array::from_fn(|c| linearne(c as u32));
        let l = |f: Farba| {
            0.2126 * lin[((f >> 16) & 0xFF) as usize]
                + 0.7152 * lin[((f >> 8) & 0xFF) as usize]
                + 0.0722 * lin[(f & 0xFF) as usize]
        };
        let lp = l(popredie);
        let m = self.mierka;
        let x0 = ((x * m).floor().max(0.0) as usize).min(self.p.sirka);
        let x1 = (((x + w) * m).ceil().max(0.0) as usize).min(self.p.sirka);
        let y0 = ((y * m).floor().max(0.0) as usize).min(self.p.vyska);
        let y1 = (((y + h) * m).ceil().max(0.0) as usize).min(self.p.vyska);
        let mut body: Vec<Farba> = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for r in y0..y1 {
            body.extend_from_slice(&self.p.body[r * self.p.sirka + x0..r * self.p.sirka + x1]);
        }
        body.sort_unstable();
        body.dedup();
        let vyhovuje = |a: u8| {
            body.iter().all(|&b| {
                let lb = l(zmiesaj(b, clona, a));
                (lp.max(lb) + 0.05) / (lp.min(lb) + 0.05) + 1e-9 >= pomer_min
            })
        };
        if vyhovuje(0) {
            return 0;
        }
        if !vyhovuje(255) {
            return 255;
        }
        // delenie intervalu: `dole` nevyhovuje, `hore` vyhovuje
        let (mut dole, mut hore) = (0u8, 255u8);
        while hore - dole > 1 {
            let stred = dole + (hore - dole) / 2;
            if vyhovuje(stred) { hore = stred } else { dole = stred }
        }
        // zmiešanie po zložkách nemusí byť v svietivosti presne monotónne – istota
        while hore < 255 && !vyhovuje(hore) {
            hore += 1;
        }
        hore
    }

    /// Clona farby `f` s krytím `a` v obdĺžniku (v bodoch), za ním plynulý prechod do nuly na dĺžke `prechod`
    /// v smere `smer` – bez viditeľnej hrany.
    #[allow(clippy::too_many_arguments)]
    pub fn clona_s_prechodom(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        f: Farba,
        a: u8,
        prechod: f32,
        smer: SmerPrechodu,
    ) {
        if a == 0 {
            return;
        }
        let m = self.mierka;
        let (ox, oy, ow, oh) = match smer {
            SmerPrechodu::Doprava => (x, y, w + prechod, h),
            SmerPrechodu::Nadol => (x, y, w, h + prechod),
            SmerPrechodu::Nahor => (x, y - prechod, w, h + prechod),
        };
        let (hx0, hy0, hx1, hy1) = self.hranice();
        let (hx0, hy0, hx1, hy1) = (hx0 as usize, hy0 as usize, hx1 as usize, hy1 as usize);
        let x0 = ((ox * m).floor().max(0.0) as usize).clamp(hx0, hx1);
        let x1 = (((ox + ow) * m).ceil().max(0.0) as usize).min(hx1).max(x0);
        let y0 = ((oy * m).floor().max(0.0) as usize).clamp(hy0, hy1);
        let y1 = (((oy + oh) * m).ceil().max(0.0) as usize).min(hy1);
        // krytie bodu podľa vzdialenosti za obdĺžnikom (0 = v ňom)
        let krytie = |za: f32| {
            let v = (za / prechod.max(1e-3)).clamp(0.0, 1.0);
            let k = 1.0 - v * v * (3.0 - 2.0 * v);
            bajt(a as f32 * k)
        };
        let sirka = self.p.sirka;
        for py in y0..y1 {
            let by = (py as f32 + 0.5) / m;
            // H84: nahor a nadol závisí krytie len od riadka – počíta sa raz na riadok (ten istý výpočet, bod po bode
            // rovnako); krytie 0 bod nemení (`zmiesaj(b, f, 0) = b`)
            let riadok = match smer {
                SmerPrechodu::Doprava => None,
                SmerPrechodu::Nadol => Some(krytie(by - (y + h))),
                SmerPrechodu::Nahor => Some(krytie(y - by)),
            };
            let body = &mut self.p.body[py * sirka + x0..py * sirka + x1];
            match riadok {
                Some(0) => {}
                Some(ka) => zmiesaj_usek(body, f, ka),
                None => {
                    for (px, b) in (x0..x1).zip(body.iter_mut()) {
                        let bx = (px as f32 + 0.5) / m;
                        *b = zmiesaj(*b, f, krytie(bx - (x + w)));
                    }
                }
            }
        }
    }

    /// Uloží plátno ako PNG.
    pub fn uloz_png(&self, cesta: &std::path::Path) -> std::io::Result<()> {
        std::fs::write(cesta, self.p.png())
    }
}

/// Základná čiara textu, ktorý má byť opticky v strede výšky `h` od `y` (stred veľkých písmen).
/// Rozdiel pomerov strán, pod ktorým sa obraz neoreže (zaokrúhlenie rozmerov na celé body – 0,5 %).
const TOLERANCIA_POMERU: f32 = 0.005;

/// **H411 (vlastník 24. 12. 23:06 – „žiadna deformácia“):** výrez obrazu `ow × oh` (ľavý horný roh a rozmer v bodoch
/// obrazu), ktorý má **rovnaký pomer strán ako cieľ** `w × h` – v strede obrazu, čo najväčší (vyplnenie cieľa
/// bez skreslenia, „cover“). Mierka je potom rovnaká na osi X aj Y. Prečo orezanie, nie vpísanie s okrajmi: mriežka
/// plagátov ostane pravidelná (rovnaké karty, žiadne pásy), plagáty zo zdrojov mimo 2 : 3 (obal DVD 0,7, sken)
/// prídu len o niekoľko percent na okraji – tak to robia bežné knižnice filmov na TV. Pomer v tolerancii
/// [`TOLERANCIA_POMERU`] = celý obraz (žiadny posun o zlomok bodu).
pub fn vyrez_bez_skreslenia(ow: usize, oh: usize, w: f32, h: f32) -> (f32, f32, f32, f32) {
    let (owf, ohf) = (ow as f32, oh as f32);
    if ow == 0 || oh == 0 || w <= 0.0 || h <= 0.0 {
        return (0.0, 0.0, owf, ohf);
    }
    let (pomer_obrazu, pomer_ciela) = (owf / ohf, w / h);
    if (pomer_obrazu / pomer_ciela - 1.0).abs() <= TOLERANCIA_POMERU {
        (0.0, 0.0, owf, ohf)
    } else if pomer_obrazu > pomer_ciela {
        // širší obraz – oreže sa vľavo a vpravo
        let kw = ohf * pomer_ciela;
        ((owf - kw) / 2.0, 0.0, kw, ohf)
    } else {
        // vyšší obraz – oreže sa hore a dole
        let kh = owf / pomer_ciela;
        (0.0, (ohf - kh) / 2.0, owf, kh)
    }
}

pub fn zakladna_v_strede(y: f32, h: f32, rez: Rez) -> f32 {
    y + (h + rez.velkost) / 2.0
}

/// Vzdialenosť bodu (dx, dy) od stredu zaobleného obdĺžnika s polovičnými rozmermi hx, hy a zaoblením r.
/// Body (stred bodu), ktoré zaoblený obdĺžnik so stredom `cx`, `cy`, polovicami `hx`, `hy` a polomerom `r` iste celé
/// pokrýva: kríž bez rohov – vodorovný pás `|dy| ≤ hy − r − 1`, `|dx| ≤ hx − 1` a zvislý pás naopak. Tam je
/// [`zaobleny`] ≤ −1, teda pokrytie 1 (rezerva 0,5 bodu na zaokrúhlenie).
fn vnutro_zaobleneho(cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> impl Fn(f32, f32) -> bool {
    move |px, py| {
        let (dx, dy) = ((px - cx).abs(), (py - cy).abs());
        (dx <= hx - 1.0 && dy <= hy - r - 1.0) || (dx <= hx - r - 1.0 && dy <= hy - 1.0)
    }
}

/// H87: body zaobleného obdĺžnika (stred `cx`, `cy`, polovičné rozmery `hx`, `hy`, polomer `r` ≤ `hx`, `hy`), ktoré
/// sú od jeho hrany ďalej ako `o` dnu – kríž zmenšený o `o`: [`zaobleny`] je tam ≤ −`o` (pre |dx| ≤ hx − r − o,
/// |dy| ≤ hy − o je qx ≤ −o a qy ≤ r − o, teda vzdialenosť ≤ max(qx, qy) − r ≤ −o, ak qy < 0, inak qy − r ≤ −o;
/// druhé rameno kríža rovnako). V každom riadku jeden súvislý úsek.
fn vnutro_s_okrajom(cx: f32, cy: f32, hx: f32, hy: f32, r: f32, o: f32) -> impl Fn(f32, f32) -> bool {
    move |px, py| {
        let (dx, dy) = ((px - cx).abs(), (py - cy).abs());
        (dx <= hx - o && dy <= hy - r - o) || (dx <= hx - r - o && dy <= hy - o)
    }
}

/// Plný úsek riadku `[vl, vp)` medzi `od` a `po`: `okraj(x)` spracuje bod mimo úseku a vráti `true` pre prvý plný
/// bod; hľadá sa zľava, potom sprava (po nájdený ľavý koniec). Tvar musí mať plné body v riadku súvislé. Prázdny
/// rozsah (`od` ≥ `po`, napr. obraz celý mimo orezania) dá prázdny úsek.
#[inline]
fn plny_usek<T>(od: T, po: T, okraj: &mut impl FnMut(T) -> bool) -> (T, T)
where
    T: Copy + PartialOrd + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + From<u8>,
{
    let jeden = T::from(1u8);
    if od >= po {
        return (od, od);
    }
    let mut vl = od;
    while vl < po && !okraj(vl) {
        vl = vl + jeden;
    }
    let mut vp = po;
    while vp > vl && !okraj(vp - jeden) {
        vp = vp - jeden;
    }
    (vl, vp)
}

/// `v.round() as u8` (aj orezanie na 0–255; NaN ostane NaN a `as` dá 0) bez volania `roundf`: `c − trunc(c)` je presné
/// a polovica sa zaokrúhli nahor ako `round` – bit po bite to isté (skúška `bajt_ako_round_a_usek_ako_zmiesaj`).
#[inline]
pub(crate) fn bajt(v: f32) -> u8 {
    let c = v.clamp(0.0, 255.0);
    let i = c as u32;
    (i + u32::from(c - i as f32 >= 0.5)) as u8
}

/// Zmieša úsek bodov s farbou `f` v pomere `a` – bod po bode ako [`zmiesaj`] (farba a pomer sú v celom úseku tie
/// isté, preto sa súčin farby a `+ 127` počíta raz a úsek ide vektorovo).
#[inline]
pub(crate) fn zmiesaj_usek(usek: &mut [Farba], f: Farba, a: u8) {
    if a == 255 {
        usek.fill(f);
        return;
    }
    let a = a as u32;
    let na = 255 - a;
    // v / 255 = (v + 1 + (v >> 8)) >> 8 pre každé v ≤ 65 534 (tu najviac 255 · 255 + 127); červená a modrá naraz
    // v dvoch 16-bitových poliach jedného u32 (súčiny ≤ 65 152 a súčet s `+ 1 + (v >> 8)` ≤ 65 407 nepretečú do
    // susedného poľa) – dve násobenia na bod namiesto troch, bez delenia
    let fa = [16u32, 8, 0].map(|s| ((f >> s) & 0xFF) * a + 127);
    let (fa_rb, fa_g) = (fa[0] << 16 | fa[2], fa[1]);
    for b in usek {
        let p = *b;
        let rb = (p & 0x00FF_00FF) * na + fa_rb;
        let rb = ((rb + 0x0001_0001 + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
        let g = ((p >> 8) & 0xFF) * na + fa_g;
        let g = (g + 1 + (g >> 8)) >> 8;
        *b = rb | g << 8;
    }
}

/// `zmiesaj(p, f, 128)` – zmes v pomere 128 (priemer vzoriek obrazu) bit po bite rovnako, bez delenia: červená
/// a modrá v dvoch 16-bitových poliach u32, v / 255 = (v + 1 + (v >> 8)) >> 8 (v ≤ 255 · 255 + 127, ako
/// [`zmiesaj_usek`]).
#[inline(always)]
fn polovica(p: Farba, f: Farba) -> Farba {
    let rb = (p & 0x00FF_00FF) * 127 + (f & 0x00FF_00FF) * 128 + 0x007F_007F;
    let rb = ((rb + 0x0001_0001 + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
    let g = ((p >> 8) & 0xFF) * 127 + ((f >> 8) & 0xFF) * 128 + 127;
    let g = (g + 1 + (g >> 8)) >> 8;
    rb | g << 8
}

/// Vodorovný priemer riadka obrazu, ktorý začína na `r` (stĺpce `s1`, `s2` každého bodu cieľa) – v jednej z dvoch
/// pamätí: ak tam už je, len vráti jej index, inak ho spočíta do tej, ktorá nedrží riadok `chran` (druhý riadok
/// toho istého bodu). Pri zväčšení býva stĺpec ten istý: `polovica(a, a)` = `a` bez horného bajtu
/// ((255 · x + 127) / 255 = x) – zmes sa vtedy vynechá, výsledok je ten istý.
fn vodorovny_priemer(
    o: &[Farba],
    ow: usize,
    stlpce: &[(usize, usize)],
    r: usize,
    chran: usize,
    kluce: &mut [usize; 2],
    pamat: &mut [Vec<Farba>; 2],
) -> usize {
    if let Some(i) = kluce.iter().position(|&k| k == r) {
        return i;
    }
    let i = usize::from(kluce[0] == chran);
    let riadok = &o[r..r + ow];
    for (v, &(s1, s2)) in pamat[i].iter_mut().zip(stlpce) {
        *v = if s1 == s2 { riadok[s1] & 0x00FF_FFFF } else { polovica(riadok[s1], riadok[s2]) };
    }
    kluce[i] = r;
    i
}

fn zaobleny(dx: f32, dy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = dx.abs() - (hx - r);
    let qy = dy.abs() - (hy - r);
    let (ax, ay) = (qx.max(0.0), qy.max(0.0));
    // mimo rohu je jedna zložka 0 a hypot(x, ±0) = |x| presne (norma IEEE 754) – volanie hypotf len v rohu
    let dlzka = if ay == 0.0 {
        ax.abs()
    } else if ax == 0.0 {
        ay.abs()
    } else {
        ax.hypot(ay)
    };
    dlzka + qx.max(qy).min(0.0) - r
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Pôvodné kreslenie obrazu (krížom vnútra a vzdialenosťou po bodoch) – meradlo pre `obraz` s plným úsekom.
    #[allow(clippy::too_many_arguments)]
    fn obraz_povodny(
        k: &mut Kreslic,
        o: &[Farba],
        ow: usize,
        oh: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    ) {
        let m = k.mierka;
        let (mut x, mut y, mut w, mut h, r) = (x * m, y * m, w * m, h * m, r * m);
        // H57: takmer celé obrazové body (zaokrúhlenie pri mierke 2/3 – 720p) sa berú ako celé, aby obraz
        // pripravený na rozmer cieľa išiel rýchlou cestou 1 : 1
        let blizko = |a: f32, b: f32| (a - b).abs() < 1e-3;
        if blizko(w, ow as f32) && blizko(h, oh as f32) && blizko(x, x.round()) && blizko(y, y.round()) {
            (x, y, w, h) = (x.round(), y.round(), ow as f32, oh as f32);
        }
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let sirka = k.p.sirka;
        let (ox0, oy0, ox1, oy1) = k.hranice();
        let (ox0, oy0, ox1, oy1) = (ox0 as usize, oy0 as usize, ox1 as usize, oy1 as usize);
        let (px0, px1) = ((x.floor().max(0.0) as usize).max(ox0), ((x + w).ceil() as usize).min(ox1));
        let (py0, py1) = ((y.floor().max(0.0) as usize).max(oy0), ((y + h).ceil() as usize).min(oy1));
        // H411: výrez bez skreslenia ako `Kreslic::obraz`
        let (kx0, ky0, kw, kh) = vyrez_bez_skreslenia(ow, oh, w, h);
        let sx =
            |px: usize, dx: f32| (kx0 + (px as f32 + dx - x) / w * kw).clamp(0.0, ow as f32 - 1.0) as usize;
        let sy =
            |py: usize, dy: f32| (ky0 + (py as f32 + dy - y) / h * kh).clamp(0.0, oh as f32 - 1.0) as usize;
        let vnutri = vnutro_zaobleneho(cx, cy, hx, hy, r);
        // 1 : 1 (obraz pripravený na rozmer cieľa, cieľ na celých bodoch): obe vzorky stĺpca aj riadka sú ten istý
        // bod obrazu a priemer `zmiesaj(a, a, 128)` = a – vnútro sa len skopíruje, bod po bode rovnako
        if ow as f32 == w && oh as f32 == h && x.fract() == 0.0 && y.fract() == 0.0 && x >= 0.0 && y >= 0.0 {
            let (ox, oy) = (x as usize, y as usize);
            for py in py0..py1 {
                let riadok = &o[(py - oy) * ow..(py - oy + 1) * ow];
                let i0 = py * sirka;
                for px in px0..px1 {
                    let (bx, by) = (px as f32 + 0.5, py as f32 + 0.5);
                    let f = riadok[px - ox];
                    if vnutri(bx, by) {
                        k.p.body[i0 + px] = f;
                        continue;
                    }
                    let kk = (0.5 - zaobleny(bx - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0);
                    if kk > 0.0 {
                        k.p.body[i0 + px] = zmiesaj(k.p.body[i0 + px], f, (kk * 255.0).round() as u8);
                    }
                }
            }
            return;
        }
        let stlpce: Vec<(usize, usize)> = (px0..px1).map(|px| (sx(px, 0.25), sx(px, 0.75))).collect();
        for py in py0..py1 {
            let (r1, r2) = (sy(py, 0.25) * ow, sy(py, 0.75) * ow);
            for (px, &(s1, s2)) in (px0..px1).zip(&stlpce) {
                let (bx, by) = (px as f32 + 0.5, py as f32 + 0.5);
                let kk = if vnutri(bx, by) {
                    1.0
                } else {
                    (0.5 - zaobleny(bx - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0)
                };
                if kk <= 0.0 {
                    continue;
                }
                let a = zmiesaj(o[r1 + s1], o[r1 + s2], 128);
                let b = zmiesaj(o[r2 + s1], o[r2 + s2], 128);
                let i = py * sirka + px;
                // H120: vnútro (k = 1) bez zaokrúhľovania – rovnaká hodnota 255
                let kr = if kk >= 1.0 { 255 } else { (kk * 255.0).round() as u8 };
                k.p.body[i] = zmiesaj(k.p.body[i], zmiesaj(a, b, 128), kr);
            }
        }
    }

    /// Pôvodný zaoblený obdĺžnik s prechodom (vzdialenosť v každom bode) – meradlo pre `obdlznik_s_prechodom`.
    #[allow(clippy::too_many_arguments)]
    fn prechod_povodny(k: &mut Kreslic, x: f32, y: f32, w: f32, h: f32, r: f32, f1: Farba, f2: Farba) {
        let m = k.mierka;
        let (x, y, w, h, r) = (x * m, y * m, w * m, h * m, r * m);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let r = r.min(hx).min(hy);
        let (ox0, oy0, sw, sh) = k.hranice();
        for py in (y.floor() as i32 - 1).max(oy0)..((y + h).ceil() as i32 + 1).min(sh) {
            for px in (x.floor() as i32 - 1).max(ox0)..((x + w).ceil() as i32 + 1).min(sw) {
                let (bx, by) = (px as f32 + 0.5, py as f32 + 0.5);
                let kk = (0.5 - zaobleny(bx - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0);
                if kk > 0.0 {
                    let t = (((bx - x) / w + (by - y) / h) / 2.0).clamp(0.0, 1.0);
                    let f = zmiesaj(f1, f2, (t * 255.0).round() as u8);
                    let i = py as usize * k.p.sirka + px as usize;
                    k.p.body[i] = zmiesaj(k.p.body[i], f, (kk * 255.0).round() as u8);
                }
            }
        }
    }

    /// Pôvodný tieň mimo tvaru (každý bod zvlášť) – meradlo pre `tien_mimo`.
    #[allow(clippy::too_many_arguments)]
    fn tien_mimo_povodny(
        k: &mut Kreslic,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        posun_y: f32,
        rozsah: f32,
        sila: u8,
    ) {
        let m = k.mierka;
        let (x, y, w, h, r, dy, roz) = (x * m, y * m, w * m, h * m, r * m, posun_y * m, rozsah * m);
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let r = r.min(hx).min(hy);
        let (ox0, oy0, sw, sh) = k.hranice();
        let vnutri = vnutro_zaobleneho(cx, cy, hx, hy, r);
        for py in ((y - roz).floor() as i32).max(oy0)..((y + h + dy + roz).ceil() as i32).min(sh) {
            for px in ((x - roz).floor() as i32).max(ox0)..((x + w + roz).ceil() as i32).min(sw) {
                let (bx, by) = (px as f32 + 0.5, py as f32 + 0.5);
                if vnutri(bx, by) {
                    continue;
                }
                let mimo = (zaobleny(bx - cx, by - cy, hx, hy, r) + 0.5).clamp(0.0, 1.0);
                if mimo <= 0.0 {
                    continue;
                }
                let d = zaobleny(bx - cx, by - cy - dy, hx, hy, r);
                let v = if d <= 0.0 { 1.0 } else { (1.0 - d / roz).max(0.0).powi(2) };
                let a = (sila as f32 * v * mimo).round() as u8;
                if a > 0 {
                    let i = py as usize * k.p.sirka + px as usize;
                    k.p.body[i] = zmiesaj(k.p.body[i], 0x000000, a);
                }
            }
        }
    }

    /// Zaoblený obdĺžnik (aj kruh, pilulka, ostrý roh, priesvitný, čiastočne mimo plátna) a obraz (1 : 1 aj
    /// zmenšený, čiastočne aj celý mimo plátna) s plným úsekom riadku = pôvodné kreslenie bod po bode – mierky 1,
    /// 2/3, 1,5.
    #[test]
    fn plny_usek_ako_po_bodoch() {
        let mut stav = 11u64;
        let mut c = |n: f32| {
            stav = stav.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (stav >> 40) as f32 / (1u64 << 24) as f32 * n
        };
        let obr: Vec<Farba> = (0..37 * 23u32).map(|i| i.wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
        for &m in &[1.0f32, 2.0 / 3.0, 1.5] {
            for i in 0..300 {
                let (w, h) = (1.0 + c(120.0), 1.0 + c(90.0));
                let (x, y) = (c(220.0) - 40.0, c(160.0) - 30.0);
                let r = match i % 4 {
                    0 => 0.0,
                    1 => w.min(h) / 2.0,
                    2 => h / 2.0,
                    _ => c(30.0),
                };
                let a = [255.0, 235.0, 128.4, 0.6][i % 4];
                let pozadie = |k: &mut Kreslic| {
                    for (j, b) in k.p.body.iter_mut().enumerate() {
                        *b = (j as u32).wrapping_mul(40_503) & 0xFF_FFFF;
                    }
                };
                let mut nove = Kreslic::novy(200.0, 150.0, m, 0);
                let mut stare = Kreslic::novy(200.0, 150.0, m, 0);
                pozadie(&mut nove);
                pozadie(&mut stare);
                nove.obdlznik_a(x, y, w, h, r, 0x3366CC, a);
                {
                    let (xx, yy, ww, hh, rr) = (x * m, y * m, w * m, h * m, r * m);
                    let (cx, cy, hx, hy) = (xx + ww / 2.0, yy + hh / 2.0, ww / 2.0, hh / 2.0);
                    let rr = rr.min(hx).min(hy);
                    let d = |px: f32, py: f32| zaobleny(px - cx, py - cy, hx, hy, rr);
                    stare.tvar_s_vnutrom(
                        xx,
                        yy,
                        xx + ww,
                        yy + hh,
                        0x3366CC,
                        a,
                        d,
                        vnutro_zaobleneho(cx, cy, hx, hy, rr),
                    );
                }
                assert!(nove.p.body == stare.p.body, "obdĺžnik {i}, mierka {m}");
                // vrstvy tieňa ikony = n zaoblených obdĺžnikov za sebou (aj s orezaním)
                let (s_, rr, posun, rozsah) = (w, w * 0.24, w * 0.05 + c(3.0), w * 0.105 + c(6.0));
                let n = (rozsah.round() as usize).clamp(3, 24);
                let orez = (i % 2 == 1).then(|| (nove.p.sirka / 3, 10, nove.p.sirka * 2 / 3, 120));
                nove.nastav_orez(orez);
                stare.nastav_orez(orez);
                nove.vrstvy_tiena(x, y, s_, rr, posun, rozsah, n, 7.0);
                for j in 0..n {
                    let e = rozsah * (1.0 - j as f32 / n as f32);
                    stare.obdlznik_a(x - e / 2.0, y + posun - e / 2.0, s_ + e, s_ + e, rr + e / 2.0, 0, 7.0);
                }
                assert!(nove.p.body == stare.p.body, "vrstvy tieňa {i}, mierka {m}");
                nove.nastav_orez(None);
                stare.nastav_orez(None);
                // tieň mimo tvaru (aj ostrý roh, priesvitný panel)
                let (posun_t, rozsah_t, sila_t) = (c(8.0), 1.0 + c(30.0), 20 + (i % 200) as u8);
                nove.tien_mimo(x, y, w, h, r, posun_t, rozsah_t, sila_t);
                tien_mimo_povodny(&mut stare, x, y, w, h, r, posun_t, rozsah_t, sila_t);
                assert!(nove.p.body == stare.p.body, "tieň mimo tvaru {i}, mierka {m}");
                nove.obdlznik_s_prechodom(x, y, w, h, r, 0x204060, 0xE0A010);
                prechod_povodny(&mut stare, x, y, w, h, r, 0x204060, 0xE0A010);
                assert!(nove.p.body == stare.p.body, "obdĺžnik s prechodom {i}, mierka {m}");
                // obraz: 1 : 1 (rozmer cieľa = rozmer obrazu, celé body) aj zmenšený
                let (ow, oh) = (37usize, 23usize);
                let (ox, oy) = ((x * m).round().max(0.0) / m, (y * m).round().max(0.0) / m);
                // orezanie: celé plátno, pás vpravo (obraz často celý mimo neho – H170), pás hore
                let pw = nove.p.sirka;
                for orez in [None, Some((pw * 2 / 3, 0, pw, 150)), Some((0, 0, pw, 20))] {
                    nove.nastav_orez(orez);
                    stare.nastav_orez(orez);
                    for (xx, yy, ww, hh) in
                        [(ox, oy, ow as f32 / m, oh as f32 / m), (x, y, w, h), (x - 300.0, y, w, h)]
                    {
                        nove.obraz(&obr, ow, oh, xx, yy, ww, hh, r.min(ww / 2.0));
                        obraz_povodny(&mut stare, &obr, ow, oh, xx, yy, ww, hh, r.min(ww / 2.0));
                        assert!(nove.p.body == stare.p.body, "obraz {i}, mierka {m}, {xx} {yy} {orez:?}");
                    }
                }
                nove.nastav_orez(None);
                stare.nastav_orez(None);
            }
        }
    }

    /// `bajt` = `round() as u8` pre všetky hodnoty f32 v −2 … 300 po krokoch 1/4096, hranice, NaN a nekonečná;
    /// `zmiesaj_usek` = `zmiesaj` bod po bode pre všetky pomery; `polovica` = `zmiesaj(·, ·, 128)`.
    #[test]
    fn bajt_ako_round_a_usek_ako_zmiesaj() {
        let mut v = -2.0f32;
        while v < 300.0 {
            assert_eq!(bajt(v), v.round() as u8, "{v}");
            v += 1.0 / 4096.0;
        }
        for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5, 254.5, 255.49, -0.5, 0.49999997, 1e30] {
            assert_eq!(bajt(x), x.round() as u8, "{x}");
        }
        let body: Vec<Farba> = (0..997u32).map(|i| i.wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
        // `zaobleny` = pôvodný vzorec s hypot vždy (bit po bite, aj ±0 a body na osiach a v rohoch)
        let mut st = 1u64;
        for _ in 0..200_000 {
            st = st.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let n = |k: u32| ((st >> k) & 0xFFFF) as f32 / 256.0 - 128.0;
            let (dx, dy, hx, hy) = (n(0).round() / 2.0, n(16), n(32).abs(), n(48).abs());
            let r = (n(8).abs() / 4.0).min(hx).min(hy);
            let povodny = {
                let (qx, qy) = (dx.abs() - (hx - r), dy.abs() - (hy - r));
                qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
            };
            assert_eq!(zaobleny(dx, dy, hx, hy, r).to_bits(), povodny.to_bits(), "{dx} {dy} {hx} {hy} {r}");
        }
        // `polovica` = `zmiesaj(·, ·, 128)` pre všetky dvojice hodnôt kanála (aj s horným bajtom)
        for x in 0..=255u32 {
            for y in 0..=255u32 {
                let (p, f) = (x << 16 | y << 8 | (x ^ y), 0xAB00_0000 | y << 16 | x << 8 | (255 - x));
                assert_eq!(polovica(p, f), zmiesaj(p, f, 128), "{p:08x} {f:08x}");
                assert_eq!(polovica(f, f), f & 0x00FF_FFFF, "{f:08x}");
            }
        }
        for a in 0..=255u8 {
            for f in [0x000000, 0xFFFFFF, 0x12_80_FE, 0xA5_3C_01] {
                let mut usek = body.clone();
                zmiesaj_usek(&mut usek, f, a);
                assert!(usek.iter().zip(&body).all(|(&n, &p)| n == zmiesaj(p, f, a)), "a {a}, f {f:06x}");
            }
        }
    }
    use crate::miery::TEXT;

    /// H120: svetlý lem s dierou (vnútro sa nepočíta) je bod po bode rovnaký ako lem počítaný v celej ploche
    /// (doterajší spôsob) – rozmery, polomery, hrúbky, necelé polohy, mierky 1, 2/3 a 2.
    #[test]
    fn h120_lem_svetla_s_dierou_rovnaky() {
        let povodny =
            |k: &mut Kreslic, x: f32, y: f32, w: f32, h: f32, r: f32, hrubka: f32, f: Farba, a_hore: u8| {
                let m = k.mierka;
                let (x, y, w, h, r, t) = (x * m, y * m, w * m, h * m, r * m, hrubka * m);
                let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
                let r = r.min(hx).min(hy);
                let (ox0, oy0, sw, sh) = k.hranice();
                for py in (y.floor() as i32).max(oy0)..((y + h * 0.6).ceil() as i32).min(sh) {
                    let v = ((py as f32 + 0.5 - y) / (h * 0.6)).clamp(0.0, 1.0);
                    let a = a_hore as f32 * (1.0 - v) * (1.0 - v);
                    for px in (x.floor() as i32).max(ox0)..((x + w).ceil() as i32).min(sw) {
                        let d = zaobleny(px as f32 + 0.5 - cx, py as f32 + 0.5 - cy, hx, hy, r);
                        let kk = (0.5 - ((d + t / 2.0).abs() - t / 2.0)).clamp(0.0, 1.0);
                        if kk > 0.0 && a > 0.0 {
                            let i = py as usize * k.p.sirka + px as usize;
                            k.p.body[i] = zmiesaj(k.p.body[i], f, (kk * a).round() as u8);
                        }
                    }
                }
            };
        let tvary: [(f32, f32, f32, f32, f32, f32); 6] = [
            (10.0, 12.0, 300.0, 80.0, 12.0, 1.0),
            (20.5, 30.25, 186.0, 115.0, 24.0, 1.0),
            (5.0, 5.0, 60.0, 60.0, 30.0, 2.0),
            (100.3, 40.7, 400.0, 120.0, 0.0, 1.5),
            (-20.0, -10.0, 200.0, 90.0, 16.0, 3.0),
            (40.0, 50.0, 18.0, 12.0, 8.0, 1.0),
        ];
        for m in [1.0, 2.0 / 3.0, 2.0] {
            for &(x, y, w, h, r, t) in &tvary {
                let mut a = Kreslic::novy(500.0, 220.0, m, 0x203040);
                let mut b = Kreslic::novy(500.0, 220.0, m, 0x203040);
                a.lem_svetla(x, y, w, h, r, t, 0xFFFFFF, 130);
                povodny(&mut b, x, y, w, h, r, t, 0xFFFFFF, 130);
                assert!(a.p.body == b.p.body, "lem {x} {y} {w} {h} {r} {t} pri mierke {m}");
            }
        }
    }

    /// H87: rám s dierou (vnútro sa nepočíta) je bod po bode rovnaký ako rám počítaný v celej ploche (doterajší
    /// spôsob) – rôzne rozmery, polomery (0 aj pilulka), hrúbky, necelé polohy, mierky 1, 2/3 a 2 a orezanie.
    #[test]
    fn h87_ram_s_dierou_rovnaky() {
        let povodny = |k: &mut Kreslic, x: f32, y: f32, w: f32, h: f32, r: f32, hrubka: f32, f: Farba| {
            let m = k.mierka;
            let (x, y, w, h, r, t) = (x * m, y * m, w * m, h * m, r * m, hrubka * m);
            let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            let r = r.min(hx).min(hy);
            k.tvar(x - t, y - t, x + w + t, y + h + t, f, 255.0, |px, py| {
                zaobleny(px - cx, py - cy, hx, hy, r).abs() - t / 2.0
            });
        };
        let tvary: [(f32, f32, f32, f32, f32, f32); 9] = [
            (10.0, 12.0, 300.0, 80.0, 12.0, 4.0),
            (20.3, 7.7, 151.4, 61.9, 30.95, 4.0),
            (5.5, 5.5, 40.0, 40.0, 20.0, 3.0),
            (33.0, 21.0, 120.0, 30.0, 0.0, 2.0),
            (12.0, 40.0, 200.0, 9.0, 4.5, 6.0),
            (60.0, 60.0, 8.0, 8.0, 4.0, 3.0),
            (2.0, 3.0, 250.0, 150.0, 40.0, 1.0),
            (14.25, 18.75, 90.5, 70.25, 50.0, 10.0),
            (-20.0, -10.0, 200.0, 100.0, 16.0, 4.0),
        ];
        let orezy = [None, Some((0, 0, 400, 260)), Some((37, 25, 151, 96)), Some((80, 0, 81, 300))];
        for m in [1.0f32, 2.0 / 3.0, 2.0] {
            for &(x, y, w, h, r, t) in &tvary {
                for orez in orezy {
                    let orez = orez.map(|(a, b, c, d): (usize, usize, usize, usize)| {
                        let s = |v: usize| (v as f32 * m) as usize;
                        (s(a), s(b), s(c), s(d))
                    });
                    let mut a = Kreslic::novy(340.0, 220.0, m, 0x204060);
                    let mut b = Kreslic::novy(340.0, 220.0, m, 0x204060);
                    a.nastav_orez(orez);
                    b.nastav_orez(orez);
                    a.ram(x, y, w, h, r, t, 0xF0E0D0);
                    povodny(&mut b, x, y, w, h, r, t, 0xF0E0D0);
                    let zle = a.p.body.iter().zip(&b.p.body).filter(|(p, q)| p != q).count();
                    assert_eq!(
                        zle,
                        0,
                        "mierka {m}, rám {:?}, orez {orez:?}: {zle} bodov iných",
                        (x, y, w, h, r, t)
                    );
                }
            }
        }
    }

    /// Obraz 1 : 1 (rýchla cesta – vnútro sa kopíruje) je bod po bode rovnaký ako ten istý obraz zväčšený dvakrát
    /// (pomalá cesta – obe vzorky 2 × 2 padnú na rovnaký bod), aj so zaoblenými rohmi na podklade.
    #[test]
    fn obraz_1_1_rovnaky_ako_vzorkovany() {
        let (w, h) = (40.0f32, 30.0f32);
        for m in [1.0f32, 2.0] {
            let (pw, ph) = ((w * m) as usize, (h * m) as usize);
            let o: Vec<Farba> =
                (0..pw * ph).map(|i| ((i as u64 * 2_654_435_761) & 0xFF_FFFF) as Farba).collect();
            let mut a = Kreslic::novy(60.0, 50.0, m, 0x336699);
            a.obraz(&o, pw, ph, 10.0, 7.0, w, h, 6.0);
            let (dw, dh) = (2 * pw, 2 * ph);
            let d: Vec<Farba> = (0..dw * dh).map(|i| o[(i / dw / 2) * pw + (i % dw) / 2]).collect();
            let mut b = Kreslic::novy(60.0, 50.0, m, 0x336699);
            b.obraz(&d, dw, dh, 10.0, 7.0, w, h, 6.0);
            assert!(a.p.body == b.p.body, "mierka {m}");
        }
    }

    /// Pôvodný tieň (pred blokom 56) – vzor pre skúšku rýchleho okraja.
    #[allow(clippy::too_many_arguments)]
    fn tien_povodny(k: &mut Kreslic, x: f32, y: f32, w: f32, h: f32, r: f32, rozsah: f32, sila: u8) {
        let n = (rozsah as usize).max(1);
        let m = k.mierka;
        let vrstva = |i: usize| {
            let s = rozsah - i as f32;
            let (x, y, w, h, r) =
                ((x - s) * m, (y - s + rozsah / 2.0) * m, (w + 2.0 * s) * m, (h + 2.0 * s) * m, (r + s) * m);
            let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            (x, y, w, h, cx, cy, hx, hy, r.min(hx).min(hy))
        };
        let (_, _, _, _, icx, icy, ihx, ihy, ir) = vrstva(n - 1);
        let vnutri = vnutro_zaobleneho(icx, icy, ihx, ihy, ir);
        let mut tabulka = [0u8; 256];
        for (c, t) in tabulka.iter_mut().enumerate() {
            let mut v = c as Farba;
            for _ in 0..n {
                v = zmiesaj(v, 0x000000, sila) & 0xFF;
            }
            *t = v as u8;
        }
        let (sw, sh) = (k.p.sirka as i32, k.p.vyska as i32);
        if ihx >= 1.0 && ihy >= 1.0 {
            for py in ((icy - ihy).floor() as i32).max(0)..((icy + ihy).ceil() as i32).min(sh) {
                for px in ((icx - ihx).floor() as i32).max(0)..((icx + ihx).ceil() as i32).min(sw) {
                    if vnutri(px as f32 + 0.5, py as f32 + 0.5) {
                        let i = py as usize * k.p.sirka + px as usize;
                        let b = k.p.body[i];
                        let t = |s: u32| (tabulka[((b >> s) & 0xFF) as usize] as Farba) << s;
                        k.p.body[i] = t(16) | t(8) | t(0);
                    }
                }
            }
        }
        let vrstvy: Vec<_> = (0..n).map(vrstva).collect();
        let (x0, y0, w0, h0, ..) = vrstvy[0];
        for py in (y0.floor() as i32 - 1).max(0)..(((y0 + h0).ceil() as i32) + 1).min(sh) {
            for px in (x0.floor() as i32 - 1).max(0)..(((x0 + w0).ceil() as i32) + 1).min(sw) {
                let (bx, by) = (px as f32 + 0.5, py as f32 + 0.5);
                if vnutri(bx, by) {
                    continue;
                }
                let i = py as usize * k.p.sirka + px as usize;
                let mut b = k.p.body[i];
                for &(_, _, _, _, cx, cy, hx, hy, r) in &vrstvy {
                    let kk = if vnutro_zaobleneho(cx, cy, hx, hy, r)(bx, by) {
                        1.0
                    } else {
                        (0.5 - zaobleny(bx - cx, by - cy, hx, hy, r)).clamp(0.0, 1.0)
                    };
                    if kk <= 0.0 {
                        break;
                    }
                    b = zmiesaj(b, 0x000000, (kk * sila as f32).round() as u8);
                }
                k.p.body[i] = b;
            }
        }
    }

    /// Rýchly okraj tieňa (riadky a stĺpce z pamäte) je bod po bode rovnaký ako pôvodný výpočet – rôzne rozmery,
    /// polomery, rozsahy, sily, mierky a polohy v rámci bodu, aj pri okraji plátna.
    #[test]
    fn tien_rychly_rovnaky_ako_povodny() {
        let mut pocet = 0;
        for &m in &[1.0f32, 1.5, 2.0] {
            for &(x, y, w, h, r, rozsah, sila) in &[
                (40.0f32, 30.0f32, 240.0f32, 360.0f32, 12.0f32, 24.0f32, 6u8),
                (40.3, 30.7, 241.6, 359.2, 12.0, 24.0, 5),
                (10.25, 5.5, 60.0, 20.0, 10.0, 8.0, 40),
                (-20.0, 50.0, 120.0, 80.0, 0.0, 16.0, 12),
                (200.0, 180.0, 150.0, 90.0, 45.0, 28.0, 9),
                (100.5, 100.5, 3.0, 3.0, 1.5, 6.0, 30),
            ] {
                let podklad = || {
                    let mut k = Kreslic::novy(380.0, 300.0, m, 0x8090A0);
                    k.obdlznik(0.0, 0.0, 190.0, 300.0, 0.0, 0xF0E0D0);
                    k
                };
                let (mut a, mut b) = (podklad(), podklad());
                a.tien(x, y, w, h, r, rozsah, sila);
                tien_povodny(&mut b, x, y, w, h, r, rozsah, sila);
                assert!(a.p.body == b.p.body, "mierka {m}: {x} {y} {w} {h} {r} {rozsah} {sila}");
                pocet += 1;
            }
        }
        assert_eq!(pocet, 18);
    }

    #[test]
    fn ciara_jedneho_bodu_je_ostra_v_kazdej_mierke() {
        for m in [1.0, 2.0] {
            let mut k = Kreslic::novy(10.0, 4.0, m, 0x000000);
            k.obdlznik(3.0, 0.0, 1.0, 4.0, 0.0, 0xFFFFFF);
            let riadok = &k.p.body[..k.p.sirka];
            let biele = riadok.iter().filter(|&&f| f == 0xFFFFFF).count();
            let sive = riadok.iter().filter(|&&f| f != 0xFFFFFF && f != 0).count();
            assert_eq!((biele, sive), (m as usize, 0), "mierka {m}");
        }
    }

    #[test]
    fn clona_sa_dopocita_podla_obrazka() {
        // svetlý text na strednej sivej: bez clony nestačí, s dopočítanou clonou áno, s o 1 menšou nie
        let mut k = Kreslic::novy(40.0, 20.0, 1.0, 0x808080);
        k.obdlznik(20.0, 0.0, 20.0, 20.0, 0.0, 0x6A6A6A);
        let a = k.potrebna_clona(0.0, 0.0, 40.0, 20.0, 0xE9EAEE, 0x131417, 4.5);
        assert!(a > 0 && a < 255, "{a}");
        let najhorsi = |a: u8| {
            k.p.body.iter().map(|&b| pomer(0xE9EAEE, zmiesaj(b, 0x131417, a))).fold(f64::MAX, f64::min)
        };
        assert!(najhorsi(a) >= 4.5 && najhorsi(a - 1) < 4.5, "{a}: {} / {}", najhorsi(a), najhorsi(a - 1));
        // tmavá plocha netreba nič
        let k = Kreslic::novy(10.0, 10.0, 1.0, 0x131417);
        assert_eq!(k.potrebna_clona(0.0, 0.0, 10.0, 10.0, 0xE9EAEE, 0x131417, 4.5), 0);
    }

    #[test]
    fn clona_s_prechodom_nema_hranu() {
        let mut k = Kreslic::novy(100.0, 1.0, 1.0, 0xFFFFFF);
        k.clona_s_prechodom(0.0, 0.0, 40.0, 1.0, 0x000000, 200, 40.0, SmerPrechodu::Doprava);
        let jas: Vec<u32> = k.p.body.iter().map(|&b| b & 0xFF).collect();
        assert_eq!(jas[0], 255 - 200);
        assert!(jas.windows(2).all(|d| d[1] >= d[0] && d[1] - d[0] <= 10), "{jas:?}");
        assert_eq!(jas[99], 255);
    }

    /// H84: clona s prechodom (krytie raz na riadok) je bod po bode rovnaká ako pôvodný výpočet v každom bode.
    #[test]
    fn h84_clona_s_prechodom_ako_povodna() {
        #[allow(clippy::too_many_arguments)]
        fn povodna(
            k: &mut Kreslic,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            f: Farba,
            a: u8,
            prechod: f32,
            smer: SmerPrechodu,
        ) {
            let m = k.mierka;
            let (ox, oy, ow, oh) = match smer {
                SmerPrechodu::Doprava => (x, y, w + prechod, h),
                SmerPrechodu::Nadol => (x, y, w, h + prechod),
                SmerPrechodu::Nahor => (x, y - prechod, w, h + prechod),
            };
            let x0 = ((ox * m).floor().max(0.0) as usize).min(k.p.sirka);
            let x1 = (((ox + ow) * m).ceil().max(0.0) as usize).min(k.p.sirka);
            let y0 = ((oy * m).floor().max(0.0) as usize).min(k.p.vyska);
            let y1 = (((oy + oh) * m).ceil().max(0.0) as usize).min(k.p.vyska);
            for py in y0..y1 {
                let by = (py as f32 + 0.5) / m;
                for px in x0..x1 {
                    let bx = (px as f32 + 0.5) / m;
                    let za = match smer {
                        SmerPrechodu::Doprava => bx - (x + w),
                        SmerPrechodu::Nadol => by - (y + h),
                        SmerPrechodu::Nahor => y - by,
                    };
                    let v = (za / prechod.max(1e-3)).clamp(0.0, 1.0);
                    let kr = 1.0 - v * v * (3.0 - 2.0 * v);
                    let i = py * k.p.sirka + px;
                    k.p.body[i] = zmiesaj(k.p.body[i], f, (a as f32 * kr).round() as u8);
                }
            }
        }
        for m in [1.0f32, 2.0 / 3.0, 2.0] {
            for smer in [SmerPrechodu::Doprava, SmerPrechodu::Nadol, SmerPrechodu::Nahor] {
                for &(x, y, w, h, a, pr) in &[
                    (0.0, 120.0, 320.0, 60.0, 110u8, 90.0),
                    (13.3, 40.7, 150.2, 33.1, 255, 0.0),
                    (-5.0, 3.0, 90.0, 20.0, 7, 300.0),
                ] {
                    let mut p = Kreslic::novy(320.0, 180.0, m, 0);
                    for (i, b) in p.p.body.iter_mut().enumerate() {
                        *b = (i as u32).wrapping_mul(2_246_822_519) & 0xFF_FFFF;
                    }
                    let mut q = Kreslic::novy(320.0, 180.0, m, 0);
                    q.p.body.clone_from(&p.p.body);
                    p.clona_s_prechodom(x, y, w, h, 0x102030, a, pr, smer);
                    povodna(&mut q, x, y, w, h, 0x102030, a, pr, smer);
                    assert!(p.p.body == q.p.body, "clona {m} {smer:?} {x} {y} {w} {h} {a} {pr}");
                }
            }
        }
    }

    /// H84: kreslenie s orezaním ([`Kreslic::nastav_orez`]) zmení len body vo výreze a tie sú bod po bode rovnaké
    /// ako pri kreslení bez orezania – všetky tvary, text, kurzíva, čísla, ikony, obraz, tiene, clony; mierka 1, 2/3, 2.
    #[test]
    fn h84_orez_bod_po_bode() {
        let o: Vec<Farba> = (0..37 * 23).map(|i| ((i as u64 * 2_654_435_761) & 0xFF_FFFF) as Farba).collect();
        let scena = |k: &mut Kreslic| {
            k.clona_s_prechodom(0.0, 140.0, 320.0, 40.0, 0x000000, 110, 60.0, SmerPrechodu::Nahor);
            k.clona_s_prechodom(10.0, 10.0, 80.0, 40.0, 0x203040, 90, 50.0, SmerPrechodu::Doprava);
            k.clona_s_prechodom(200.0, 5.0, 100.0, 20.0, 0x405060, 200, 30.0, SmerPrechodu::Nadol);
            k.tien(30.0, 30.0, 120.0, 70.0, 12.0, 10.0, 18);
            k.tien_mimo(170.0, 40.0, 90.0, 60.0, 14.0, 6.0, 12.0, 80);
            k.obdlznik_a(20.0, 100.0, 280.0, 70.0, 24.0, 0x1A1B1E, 235.0);
            k.obdlznik_s_prechodom(180.0, 20.0, 60.0, 50.0, 12.0, 0xFF0000, 0x0000FF);
            k.lem_svetla(180.0, 20.0, 60.0, 50.0, 12.0, 1.5, 0xFFFFFF, 90);
            k.ram(40.0, 110.0, 100.0, 40.0, 20.0, 3.0, 0xFFCC00);
            k.kruh(250.0, 130.0, 14.0, 0xEEEEEE);
            k.ciara((5.0, 170.0), (310.0, 95.0), 2.5, 0x00FF88);
            k.mnohouholnik(&[(100.0, 10.0), (160.0, 60.0), (90.0, 80.0)], 0x8844FF);
            k.text("Film – Žltý kôň 1:23:45", 30.0, 135.0, TEXT, 0xFFFFFF);
            k.text_kurziva("kurzíva ťahá", 150.0, 160.0, TEXT, 0xCCCCCC);
            k.cisla("–0:12:09", 200.0, 120.0, TEXT, 0xFFFFFF);
            k.ikona(crate::ikony::Ikona::Pauza, 60.0, 40.0, 40.0, 0xFFFFFF);
            k.ikona(crate::ikony::Ikona::Dalsia, 110.0, 120.0, 30.0, 0xFFFFFF);
            k.obraz(&o, 37, 23, 260.0, 60.0, 50.0, 30.0, 6.0);
            k.clona(0.0, 0.0, 50.0, 180.0, 0x000000, 60);
        };
        for m in [1.0f32, 2.0 / 3.0, 2.0] {
            let mut cela = Kreslic::novy(320.0, 180.0, m, 0x112233);
            scena(&mut cela);
            let (pw, ph) = (cela.p.sirka, cela.p.vyska);
            for &(x0, y0, x1, y1) in &[
                (0, 0, pw, ph),
                (pw / 4, ph / 3, pw / 2 + 7, ph * 3 / 4),
                (0, ph / 2, pw, ph / 2 + 9),
                (pw - 5, 0, pw + 40, ph),
                (13, 17, 14, 18),
                (30, 30, 30, 90),
            ] {
                let mut k = Kreslic::novy(320.0, 180.0, m, 0);
                for (i, b) in k.p.body.iter_mut().enumerate() {
                    *b = (i as u32).wrapping_mul(2_246_822_519) & 0xFF_FFFF;
                }
                let pred = k.p.body.clone();
                let (vx1, vy1) = (x1.min(pw), y1.min(ph));
                k.p.vypln(x0 as i32, y0 as i32, vx1 as i32 - x0 as i32, vy1 as i32 - y0 as i32, 0x112233);
                k.nastav_orez(Some((x0, y0, x1, y1)));
                scena(&mut k);
                for py in 0..ph {
                    for px in 0..pw {
                        let i = py * pw + px;
                        let vnutri = px >= x0 && px < vx1 && py >= y0 && py < vy1;
                        let cakane = if vnutri { cela.p.body[i] } else { pred[i] };
                        assert_eq!(
                            k.p.body[i],
                            cakane,
                            "mierka {m} výrez {:?} bod {px} {py}",
                            (x0, y0, x1, y1)
                        );
                    }
                }
            }
        }
    }

    /// H27: zaoblený obdĺžnik s rýchlym vnútrom je bod po bode rovnaký ako tvar počítaný vzdialenosťou v každom bode.
    #[test]
    fn obdlznik_rychle_vnutro_rovnake() {
        for &(mierka, x, y, w, h, r, a) in &[
            (1.0, 10.0, 12.0, 200.0, 140.0, 24.0, 255.0),
            (1.0, 10.3, 12.7, 120.4, 60.2, 0.0, 30.0),
            (2.0, -15.0, 5.0, 300.0, 40.0, 80.0, 128.0),
            (1.5, 0.0, 0.0, 240.0, 180.0, 0.0, 20.0),
            (1.0, 50.0, 50.0, 3.0, 2.0, 1.0, 200.0),
            (0.5, 30.0, 20.0, 100.0, 90.0, 45.0, 12.0),
        ] {
            let mut p = Kreslic::novy(240.0, 180.0, mierka, 0);
            for (i, b) in p.p.body.iter_mut().enumerate() {
                *b = (i as u32).wrapping_mul(2_246_822_519) & 0xFF_FFFF;
            }
            let mut q = Kreslic::novy(240.0, 180.0, mierka, 0);
            q.p.body.clone_from(&p.p.body);
            p.obdlznik_a(x, y, w, h, r, 0x3366CC, a);
            let (x, y, w, h, r) = (x * mierka, y * mierka, w * mierka, h * mierka, r * mierka);
            let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            let r = r.min(hx).min(hy);
            q.tvar(x, y, x + w, y + h, 0x3366CC, a, |px, py| zaobleny(px - cx, py - cy, hx, hy, r));
            assert!(p.p.body == q.p.body, "obdĺžnik {mierka} {x} {y} {w} {h} {r} {a}");
        }
    }

    /// H27: tieň mimo tvaru s preskočeným vnútrom je bod po bode rovnaký ako počítaný v každom bode.
    #[test]
    fn tien_mimo_rychle_vnutro_rovnake() {
        for &(mierka, x, y, w, h, r, dy, roz, sila) in &[
            (1.0, 30.0, 20.0, 160.0, 110.0, 24.0, 10.0, 28.0, 90u8),
            (1.5, 10.2, 5.7, 90.3, 40.1, 0.0, 4.0, 12.0, 40),
            (0.5, 60.0, 60.0, 3.0, 2.0, 1.0, 2.0, 6.0, 255),
        ] {
            let mut p = Kreslic::novy(240.0, 180.0, mierka, 0);
            for (i, b) in p.p.body.iter_mut().enumerate() {
                *b = (i as u32).wrapping_mul(3_266_489_917) & 0xFF_FFFF;
            }
            let mut q = Kreslic::novy(240.0, 180.0, mierka, 0);
            q.p.body.clone_from(&p.p.body);
            p.tien_mimo(x, y, w, h, r, dy, roz, sila);
            // vzor: pôvodný výpočet v každom bode
            let m = mierka;
            let (x, y, w, h, r, dy, roz) = (x * m, y * m, w * m, h * m, r * m, dy * m, roz * m);
            let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            let r = r.min(hx).min(hy);
            let (sw, sh) = (q.p.sirka as i32, q.p.vyska as i32);
            for py in ((y - roz).floor() as i32).max(0)..((y + h + dy + roz).ceil() as i32).min(sh) {
                for px in ((x - roz).floor() as i32).max(0)..((x + w + roz).ceil() as i32).min(sw) {
                    let (bx, by) = (px as f32 + 0.5, py as f32 + 0.5);
                    let mimo = (zaobleny(bx - cx, by - cy, hx, hy, r) + 0.5).clamp(0.0, 1.0);
                    if mimo <= 0.0 {
                        continue;
                    }
                    let d = zaobleny(bx - cx, by - cy - dy, hx, hy, r);
                    let v = if d <= 0.0 { 1.0 } else { (1.0 - d / roz).max(0.0).powi(2) };
                    let a = (sila as f32 * v * mimo).round() as u8;
                    if a > 0 {
                        let i = py as usize * q.p.sirka + px as usize;
                        q.p.body[i] = zmiesaj(q.p.body[i], 0x000000, a);
                    }
                }
            }
            assert!(p.p.body == q.p.body, "tieň mimo {mierka} {x} {y}");
        }
    }

    /// H27: rýchly tieň (vnútro tabuľkou) je bod po bode rovnaký ako vrstvy cez `obdlznik_a`.
    #[test]
    fn tien_rovnaky_ako_vrstvy() {
        for &(mierka, x, y, w, h, r, rozsah, sila) in &[
            (1.0, 40.0, 30.0, 200.0, 120.0, 24.0, 32.0, 6u8),
            (1.0, 10.5, 7.25, 90.0, 60.0, 12.0, 12.5, 40),
            (2.0, 20.0, 20.0, 120.0, 80.0, 30.0, 16.0, 255),
            (1.0, 100.0, 80.0, 6.0, 4.0, 2.0, 8.0, 90),
            (1.5, -20.0, -10.0, 260.0, 200.0, 0.0, 3.0, 128),
        ] {
            let mut a = Kreslic::novy(240.0, 180.0, mierka, 0);
            for (i, b) in a.p.body.iter_mut().enumerate() {
                *b = (i as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF;
            }
            let mut b = Kreslic::novy(240.0, 180.0, mierka, 0);
            b.p.body.clone_from(&a.p.body);
            a.tien(x, y, w, h, r, rozsah, sila);
            let n = (rozsah as usize).max(1);
            for i in 0..n {
                let s = rozsah - i as f32;
                b.obdlznik_a(
                    x - s,
                    y - s + rozsah / 2.0,
                    w + 2.0 * s,
                    h + 2.0 * s,
                    r + s,
                    0x000000,
                    sila as f32,
                );
            }
            assert!(a.p.body == b.p.body, "tieň {mierka} {x} {y} {w} {h} {r} {rozsah} {sila}");
        }
    }

    #[test]
    fn cisla_rovnakej_sirky() {
        let k = Kreslic::novy(10.0, 10.0, 1.0, 0);
        assert!((k.sirka_cisel("1:11", TEXT) - k.sirka_cisel("8:88", TEXT)).abs() < 1e-4);
        assert!((k.sirka_cisel("100", TEXT) - k.sirka_cisel("999", TEXT)).abs() < 1e-4);
    }

    #[test]
    fn dvojnasobna_mierka_ma_dvojnasobny_rozmer() {
        let a = Kreslic::novy(320.0, 52.0, 1.0, 0);
        let b = Kreslic::novy(320.0, 52.0, 2.0, 0);
        assert_eq!((b.p.sirka, b.p.vyska), (2 * a.p.sirka, 2 * a.p.vyska));
        assert_eq!(a.rozmer(), b.rozmer());
        assert!((b.sirka("Uložiť", TEXT) - a.sirka("Uložiť", TEXT)).abs() < 0.6);
    }

    /// H36: zrýchlený obraz je bod po bode rovnaký ako pôvodný výpočet (vzorky a vzdialenosť po bodoch) – rôzne
    /// polohy, rozmery, polomery, mierky aj presah cez okraj plátna.
    #[test]
    fn obraz_bod_po_bode_ako_po_bodoch() {
        #[allow(clippy::too_many_arguments)]
        fn povodny(
            k: &mut Kreslic,
            o: &[Farba],
            ow: usize,
            oh: usize,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            r: f32,
        ) {
            let m = k.mierka;
            let (x, y, w, h, r) = (x * m, y * m, w * m, h * m, r * m);
            let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            let sirka = k.p.sirka;
            for py in (y.floor().max(0.0) as usize)..((y + h).ceil() as usize).min(k.p.vyska) {
                for px in (x.floor().max(0.0) as usize)..((x + w).ceil() as usize).min(sirka) {
                    let kr = (0.5 - zaobleny(px as f32 + 0.5 - cx, py as f32 + 0.5 - cy, hx, hy, r))
                        .clamp(0.0, 1.0);
                    if kr <= 0.0 {
                        continue;
                    }
                    // H411: výrez bez skreslenia (rovnaká mierka na osi X aj Y)
                    let (kx0, ky0, kw, kh) = vyrez_bez_skreslenia(ow, oh, w, h);
                    let vzorka = |dx: f32, dy: f32| {
                        let sx = (kx0 + (px as f32 + dx - x) / w * kw).clamp(0.0, ow as f32 - 1.0) as usize;
                        let sy = (ky0 + (py as f32 + dy - y) / h * kh).clamp(0.0, oh as f32 - 1.0) as usize;
                        o[sy * ow + sx]
                    };
                    let a = zmiesaj(vzorka(0.25, 0.25), vzorka(0.75, 0.25), 128);
                    let b = zmiesaj(vzorka(0.25, 0.75), vzorka(0.75, 0.75), 128);
                    let i = py * sirka + px;
                    k.p.body[i] = zmiesaj(k.p.body[i], zmiesaj(a, b, 128), (kr * 255.0).round() as u8);
                }
            }
        }
        let (ow, oh) = (97usize, 61usize);
        let obr: Vec<Farba> =
            (0..ow * oh).map(|i| (i as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
        for m in [1.0, 1.5, 2.0] {
            for (x, y, w, h, r) in [
                (10.0, 12.0, 120.0, 70.0, 24.0),
                (3.3, 7.7, 63.4, 40.2, 12.0),
                (-20.5, -9.25, 90.0, 50.0, 30.0),
                (150.0, 80.0, 80.0, 60.0, 100.0),
                (20.0, 20.0, 1.5, 0.75, 0.0),
            ] {
                let mut a = Kreslic::novy(200.0, 120.0, m, 0x203040);
                let mut b = Kreslic::novy(200.0, 120.0, m, 0x203040);
                a.obraz(&obr, ow, oh, x, y, w, h, r);
                povodny(&mut b, &obr, ow, oh, x, y, w, h, r);
                assert!(a.p.body == b.p.body, "mierka {m}, obdĺžnik {x} {y} {w} {h} {r}");
            }
        }
    }

    /// Mnohouholník po riadkoch je bod po bode rovnaký ako pôvodný výpočet bod po bode – vypuklé, vydutné,
    /// samopretínajúce sa, s opakovanými bodmi, vodorovnými a zvislými hranami, drobné aj väčšie ako plátno,
    /// s orezaním a v mierkach 1, 2/3, 1,5.
    #[test]
    fn mnohouholnik_po_riadkoch_ako_po_bodoch() {
        let mut stav = 29u64;
        let mut c = |n: f32| {
            stav = stav.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (stav >> 40) as f32 / (1u64 << 24) as f32 * n
        };
        let orezy = [None, Some((13, 7, 150, 111)), Some((60, 40, 61, 140)), Some((0, 0, 0, 0))];
        for &m in &[1.0f32, 2.0 / 3.0, 1.5] {
            for i in 0..1200 {
                let n = [3usize, 4, 5, 7, 12, 40, 2, 1][i % 8];
                let (cx, cy, s) = (c(260.0) - 30.0, c(200.0) - 25.0, 0.3 + c(90.0));
                let body: Vec<(f32, f32)> = match i % 5 {
                    // hviezdica / vydutý tvar okolo stredu
                    0 => (0..n)
                        .map(|k| {
                            let u = k as f32 / n as f32 * std::f32::consts::TAU + c(0.3);
                            let r = s * if k % 2 == 0 { 1.0 } else { 0.35 + c(0.5) };
                            (cx + r * u.cos(), cy + r * u.sin())
                        })
                        .collect(),
                    // náhodné body (samopretínanie)
                    1 => (0..n).map(|_| (cx + c(2.0 * s) - s, cy + c(2.0 * s) - s)).collect(),
                    // body na mriežke (vodorovné a zvislé hrany, celé a polovičné súradnice, opakované body)
                    2 => (0..n)
                        .map(|_| (((cx + c(s)) * 2.0).round() / 2.0, ((cy + c(s)) * 2.0).round() / 2.0))
                        .collect(),
                    // vypuklý mnohouholník (kruh z úsečiek)
                    3 => (0..n.max(3))
                        .map(|k| {
                            let u = k as f32 / n.max(3) as f32 * std::f32::consts::TAU;
                            (cx + s * u.cos(), cy + s * 0.6 * u.sin())
                        })
                        .collect(),
                    // väčší ako plátno
                    _ => vec![(-500.0 + c(10.0), -300.0), (900.0, -200.0 + c(10.0)), (cx, 700.0), (cx, cy)],
                };
                let pozadie = |k: &mut Kreslic| {
                    for (j, b) in k.p.body.iter_mut().enumerate() {
                        *b = (j as u32).wrapping_mul(40_503) & 0xFF_FFFF;
                    }
                };
                let mut nove = Kreslic::novy(200.0, 150.0, m, 0);
                let mut stare = Kreslic::novy(200.0, 150.0, m, 0);
                let orez = orezy[i % orezy.len()];
                nove.nastav_orez(orez);
                stare.nastav_orez(orez);
                pozadie(&mut nove);
                pozadie(&mut stare);
                let px: Vec<(f32, f32)> = body.iter().map(|b| (b.0 * m, b.1 * m)).collect();
                nove.mnohouholnik(&body, 0x3366CC);
                stare.mnohouholnik_po_bodoch(&px, 0x3366CC);
                assert!(nove.p.body == stare.p.body, "mierka {m}, pokus {i}, body {body:?}, orez {orez:?}");
            }
        }
    }

    /// Úsečka po úsekoch riadkov je bod po bode rovnaká ako po bodoch celého obdĺžnika – šikmé, vodorovné, zvislé,
    /// takmer vodorovné, bod (a = b), tenké aj hrubé, s orezaním a v mierkach.
    #[test]
    fn ciara_po_usekoch_ako_po_bodoch() {
        let mut stav = 71u64;
        let mut c = |n: f32| {
            stav = stav.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (stav >> 40) as f32 / (1u64 << 24) as f32 * n
        };
        let orezy = [None, Some((13, 7, 150, 111)), Some((60, 40, 61, 140))];
        for &m in &[1.0f32, 2.0 / 3.0, 1.5] {
            for i in 0..3000 {
                let a = (c(260.0) - 30.0, c(200.0) - 25.0);
                let b = match i % 6 {
                    0 => (a.0 + c(40.0) - 20.0, a.1),
                    1 => (a.0, a.1 + c(40.0) - 20.0),
                    2 => (a.0 + c(80.0) - 40.0, a.1 + c(0.002) - 0.001),
                    3 => a,
                    _ => (c(260.0) - 30.0, c(200.0) - 25.0),
                };
                let h = [0.3, 1.0, 1.5, 2.6, 7.0, 21.0][i % 6] * (0.5 + c(1.0));
                let mut nove = Kreslic::novy(200.0, 150.0, m, 0);
                let mut stare = Kreslic::novy(200.0, 150.0, m, 0);
                let orez = orezy[i % orezy.len()];
                nove.nastav_orez(orez);
                stare.nastav_orez(orez);
                for k in [&mut nove, &mut stare] {
                    for (j, p) in k.p.body.iter_mut().enumerate() {
                        *p = (j as u32).wrapping_mul(40_503) & 0xFF_FFFF;
                    }
                }
                nove.ciara(a, b, h, 0xE0C020);
                stare.ciara_po_bodoch((a.0 * m, a.1 * m), (b.0 * m, b.1 * m), h * m, 0xE0C020);
                assert!(nove.p.body == stare.p.body, "mierka {m}, pokus {i}, {a:?} {b:?} {h}, orez {orez:?}");
            }
        }
    }

    /// Vnútro obdĺžnika s prechodom po úsekoch rovnakej farby je bod po bode rovnaké ako pôvodný výpočet –
    /// široké (dlhé úseky), úzke, záporná a nulová šírka či výška, s orezaním a v mierkach.
    #[test]
    fn prechod_po_usekoch_ako_po_bodoch() {
        let mut stav = 5u64;
        let mut c = |n: f32| {
            stav = stav.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (stav >> 40) as f32 / (1u64 << 24) as f32 * n
        };
        let orezy = [None, Some((13, 7, 900, 51)), Some((300, 0, 301, 80))];
        for &m in &[1.0f32, 2.0 / 3.0, 1.5] {
            for i in 0..600 {
                let w = match i % 6 {
                    0 => 3000.0 * c(1.0),
                    1 => 40.0 * c(1.0),
                    2 => -30.0 * c(1.0),
                    3 => 0.0,
                    _ => 200.0 + c(900.0),
                };
                let h = if i % 11 == 0 { 0.0 } else { 1.0 + c(80.0) };
                let (x, y) = (c(500.0) - 200.0, c(60.0) - 20.0);
                let r = [0.0, 6.0, h / 2.0][i % 3];
                let (f1, f2) = match i % 3 {
                    0 => (0x101828, 0x4A2A70),
                    1 => (0x000000, 0xFFFFFF),
                    _ => (0x7F7F7F, 0x808081),
                };
                let mut nove = Kreslic::novy(1000.0, 60.0, m, 0);
                let mut stare = Kreslic::novy(1000.0, 60.0, m, 0);
                let orez = orezy[i % orezy.len()];
                nove.nastav_orez(orez);
                stare.nastav_orez(orez);
                for k in [&mut nove, &mut stare] {
                    for (j, p) in k.p.body.iter_mut().enumerate() {
                        *p = (j as u32).wrapping_mul(40_503) & 0xFF_FFFF;
                    }
                }
                nove.obdlznik_s_prechodom(x, y, w, h, r, f1, f2);
                prechod_povodny(&mut stare, x, y, w, h, r, f1, f2);
                assert!(
                    nove.p.body == stare.p.body,
                    "mierka {m}, pokus {i}, {x} {y} {w} {h} {r}, orez {orez:?}"
                );
            }
        }
    }

    /// Zmenšený a zväčšený obraz s vodorovným priemerom raz pre riadok obrazu je bod po bode rovnaký ako pôvodný
    /// výpočet – zmenšenie 0,2 až 1, zväčšenie 1 až 5, rôzne pomery strán, zaoblenie, orezanie a mierky.
    #[test]
    fn obraz_s_pamatou_riadkov_ako_po_bodoch() {
        let mut stav = 13u64;
        let mut c = |n: f32| {
            stav = stav.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (stav >> 40) as f32 / (1u64 << 24) as f32 * n
        };
        let (ow, oh) = (158usize, 91usize);
        let obr: Vec<Farba> =
            (0..ow * oh).map(|j| (j as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
        let orezy = [None, Some((13, 7, 290, 200)), Some((100, 0, 101, 240))];
        for &m in &[1.0f32, 2.0 / 3.0, 1.5] {
            for i in 0..300 {
                let f = [0.2, 0.5, 0.9, 1.0, 1.7, 3.0, 5.0][i % 7] * (0.9 + c(0.2));
                let g = f * (0.6 + c(0.8));
                let (w, h) = (ow as f32 * f / m, oh as f32 * g / m);
                let (x, y) = (c(300.0) - 100.0, c(240.0) - 80.0);
                let r = [0.0, 6.0, 40.0][i % 3];
                let mut nove = Kreslic::novy(320.0, 240.0, m, 0);
                let mut stare = Kreslic::novy(320.0, 240.0, m, 0);
                let orez = orezy[i % orezy.len()];
                nove.nastav_orez(orez);
                stare.nastav_orez(orez);
                for k in [&mut nove, &mut stare] {
                    for (j, p) in k.p.body.iter_mut().enumerate() {
                        *p = (j as u32).wrapping_mul(40_503) & 0xFF_FFFF;
                    }
                }
                nove.obraz(&obr, ow, oh, x, y, w, h, r);
                obraz_povodny(&mut stare, &obr, ow, oh, x, y, w, h, r);
                assert!(
                    nove.p.body == stare.p.body,
                    "mierka {m}, pokus {i}, {x} {y} {w} {h} {r}, orez {orez:?}"
                );
            }
        }
    }

    /// Tieň s orezaním (aj cez stred, len naľavo či napravo od stredu, len pás) je vnútri orezania bod po bode ako
    /// pôvodný výpočet celého tieňa a mimo neho sa nemení – vnútro sa preskakuje po úsekoch.
    #[test]
    fn tien_s_orezanim_ako_povodny() {
        for &m in &[1.0f32, 1.5, 2.0 / 3.0] {
            for &(x, y, w, h, r, rozsah, sila) in &[
                (40.0f32, 30.0f32, 240.0f32, 200.0f32, 12.0f32, 24.0f32, 6u8),
                (40.3, 30.7, 241.6, 159.2, 30.0, 24.0, 5),
                (10.25, 5.5, 60.0, 20.0, 10.0, 8.0, 40),
                (100.5, 100.5, 3.0, 3.0, 1.5, 6.0, 30),
            ] {
                let podklad = || {
                    let mut k = Kreslic::novy(380.0, 300.0, m, 0x8090A0);
                    k.obdlznik(0.0, 0.0, 190.0, 300.0, 0.0, 0xF0E0D0);
                    k
                };
                let mut cely = podklad();
                tien_povodny(&mut cely, x, y, w, h, r, rozsah, sila);
                let (sw, sh) = (cely.p.sirka, cely.p.vyska);
                let stred = (((x + w / 2.0) * m) as usize).min(sw - 1);
                for orez in [
                    (0, 0, sw, sh),
                    (stred.saturating_sub(7), 0, (stred + 9).min(sw), sh),
                    (0, 40, stred / 2, sh),
                    ((stred + 30).min(sw - 1), 0, sw, sh),
                    (13, 57, stred, 58),
                ] {
                    let mut a = podklad();
                    a.nastav_orez(Some(orez));
                    a.tien(x, y, w, h, r, rozsah, sila);
                    let zaklad = podklad();
                    for py in 0..sh {
                        for px in 0..sw {
                            let i = py * sw + px;
                            let dnu = px >= orez.0 && px < orez.2 && py >= orez.1 && py < orez.3;
                            let ocak = if dnu { cely.p.body[i] } else { zaklad.p.body[i] };
                            assert_eq!(
                                a.p.body[i], ocak,
                                "mierka {m}, {x} {y} {w} {h} {r}, orez {orez:?}, bod {px} {py}"
                            );
                        }
                    }
                }
            }
        }
    }
}

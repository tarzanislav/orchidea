//! H36: skladanie výrezu obrazovky z uložených kusov (vyrovnávacia pamäť dlaždíc) – chladný systém, odozva
//! ovládača.
//!
//! Obrazovka = statický podklad + kusy (prvok v stave normálny alebo zameraný, panel, hlavička …) nakreslené
//! v pevnom poradí. Každý kus sa nakreslí **raz** na podklad so **značkou** (horný bajt bodu 0xFF – kreslenie ho pri
//! každom zápise vynuluje, lebo farby skladá po zložkách) a uložia sa len body, ktoré kus naozaj zapísal. Výrez sa
//! potom zloží kópiou: podklad, na ňom body kusov.
//!
//! **Bod po bode rovnaké ako kreslenie celého obrazu:** bod, do ktorého zapísal jediný kus, má hodnotu ako pri
//! kreslení kusu priamo na podklad (pred ním do bodu nikto nezapísal, po ňom tiež nie). Kusy, ktorých zapísané body
//! sa prekrývajú (napr. tieň zameranej karty nad susednou kartou), sa nakreslia **spolu v pôvodnom poradí** a uložia
//! ako skupina – aj tá sa pri ďalšom rovnakom stave len kopíruje.
//!
//! Pamäť: najviac [`LIMIT_BAJTOV`]; pri prekročení sa zahodia najdlhšie nepoužité kusy.

use orchidea_pismo::Platno;
use orchidea_vzhlad::kreslic::Kreslic;
use std::collections::HashMap;
use std::hash::Hash;

/// Horný bajt bodu na podklade so značkou; kreslenie ho pri zápise vynuluje (`zmiesaj` skladá zložky RGB).
const ZNACKA: u32 = 0xFF00_0000;

/// Najviac pamäte na uložené kusy (body a úseky); pri 1080p asi dvojnásobok všetkých kusov Domova v oboch stavoch.
pub const LIMIT_BAJTOV: usize = 16 << 20;

/// Obdĺžnik v obrazových bodoch: `[x0, x1) × [y0, y1)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rozsah {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl Rozsah {
    fn prazdny(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    fn prienik(&self, o: &Rozsah) -> bool {
        !self.prazdny()
            && !o.prazdny()
            && self.x0 < o.x1
            && o.x0 < self.x1
            && self.y0 < o.y1
            && o.y0 < self.y1
    }

    fn spoj(&self, o: &Rozsah) -> Rozsah {
        Rozsah { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
}

/// Kus na zloženie: kľúč (čo a v akom stave) a odhad, kam kreslí (obrazové body, s rezervou).
#[derive(Debug, Clone)]
pub struct Kandidat<K> {
    pub kluc: K,
    pub odhad: Rozsah,
}

/// Uložený obraz kusu (alebo skupiny): len zapísané body po úsekoch riadkov.
#[derive(Debug)]
struct Obrazec {
    /// najmenší obdĺžnik so všetkými zapísanými bodmi
    rozsah: Rozsah,
    /// úseky (riadok, prvý stĺpec, počet) v poradí riadkov a stĺpcov; body za sebou v `body`
    useky: Vec<(u32, u32, u32)>,
    body: Vec<u32>,
    pouzity: u64,
}

impl Obrazec {
    fn bajty(&self) -> usize {
        self.body.len() * 4 + self.useky.len() * 12
    }

    /// Majú dva obrazce spoločný zapísaný bod?
    fn prekryva(&self, o: &Obrazec) -> bool {
        if !self.rozsah.prienik(&o.rozsah) {
            return false;
        }
        let (a, b) = (&self.useky, &o.useky);
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            let (ay, ax, an) = a[i];
            let (by, bx, bn) = b[j];
            if ay < by || (ay == by && ax + an <= bx) {
                i += 1;
            } else if by < ay || (ay == by && bx + bn <= ax) {
                j += 1;
            } else {
                return true;
            }
        }
        false
    }

    /// Body obrazca do výrezu `v` s ľavým horným rohom (`x0`, `y0`) v obraze.
    fn do_vyrezu(&self, v: &mut Platno, x0: usize, y0: usize) {
        let (x1, y1) = (x0 + v.sirka, y0 + v.vyska);
        let mut zac = 0usize;
        for &(y, x, n) in &self.useky {
            let (y, x, n) = (y as usize, x as usize, n as usize);
            let body = &self.body[zac..zac + n];
            zac += n;
            if y < y0 || y >= y1 {
                continue;
            }
            let (a, b) = (x.max(x0), (x + n).min(x1));
            if a < b {
                let r = (y - y0) * v.sirka;
                v.body[r + a - x0..r + b - x0].copy_from_slice(&body[a - x..b - x]);
            }
        }
    }
}

/// Pamäť kusov jednej obrazovky (platí pre jeden podklad a jednu verziu obsahu).
#[derive(Debug)]
pub struct Skladanie<K> {
    obrazce: HashMap<Vec<K>, Obrazec>,
    prekryv: HashMap<(K, K), bool>,
    bajty: usize,
    kolo: u64,
    /// plátno kresliča má značky (podklad | [`ZNACKA`]); po kreslení celého obrazu inak nie
    znacky: bool,
    /// meranie: kusov nakreslených v poslednom skladaní (0 = všetko z pamäte)
    pub nakreslene: usize,
}

impl<K> Default for Skladanie<K> {
    fn default() -> Self {
        Skladanie {
            obrazce: HashMap::new(),
            prekryv: HashMap::new(),
            bajty: 0,
            kolo: 0,
            znacky: false,
            nakreslene: 0,
        }
    }
}

impl<K: Clone + Eq + Hash> Skladanie<K> {
    /// Zahodí všetky uložené kusy (iný obsah).
    pub fn vycisti(&mut self) {
        self.obrazce.clear();
        self.prekryv.clear();
        self.bajty = 0;
    }

    /// Plátno kresliča sa zmenilo mimo skladania (kreslenie celého obrazu) – pred ďalším skladaním treba značky.
    pub fn platno_zmenene(&mut self) {
        self.znacky = false;
    }

    /// Uložené bajty (body a úseky).
    pub fn bajty(&self) -> usize {
        self.bajty
    }

    /// Zloží výrez `v` z podkladu `zaklad` a kusov `kusy` (v poradí kreslenia). `k` je kreslič s plátnom celej
    /// obrazovky (slúži na kreslenie chýbajúcich kusov), `kresli(k, i)` nakreslí kus `kusy[i]`.
    pub fn zloz(
        &mut self,
        k: &mut Kreslic,
        zaklad: &[u32],
        kusy: &[Kandidat<K>],
        v: Rozsah,
        kresli: &mut dyn FnMut(&mut Kreslic, usize),
    ) -> Platno {
        self.kolo += 1;
        self.nakreslene = 0;
        if !self.znacky {
            for (b, z) in k.p.body.iter_mut().zip(zaklad) {
                *b = z | ZNACKA;
            }
            self.znacky = true;
        }
        // výber: kusy, ktorých obraz (alebo odhad, kým nie je nakreslený) zasahuje do výrezu
        let mut vybrane: Vec<usize> = Vec::new();
        let mut v_zozname = vec![false; kusy.len()];
        for (i, je) in v_zozname.iter_mut().enumerate() {
            if self.rozsah_kusu(k, zaklad, kusy, i, &v, kresli).is_some() {
                vybrane.push(i);
                *je = true;
            }
        }
        // skupiny kusov so spoločnými bodmi – celé súvislé skupiny (aj s kusmi mimo výrezu), aby bol kľúč skupiny
        // rovnaký pre každý výrez
        let mut fronta = vybrane.clone();
        while let Some(m) = fronta.pop() {
            let rm = self.obrazce[std::slice::from_ref(&kusy[m].kluc)].rozsah;
            for q in 0..kusy.len() {
                if v_zozname[q] || self.rozsah_kusu(k, zaklad, kusy, q, &rm, kresli).is_none() {
                    continue;
                }
                if self.prekryvaju(&kusy[m].kluc, &kusy[q].kluc) {
                    v_zozname[q] = true;
                    vybrane.push(q);
                    fronta.push(q);
                }
            }
        }
        vybrane.sort_unstable();
        let mut rodic: Vec<usize> = (0..vybrane.len()).collect();
        fn koren(r: &mut [usize], mut i: usize) -> usize {
            while r[i] != i {
                r[i] = r[r[i]];
                i = r[i];
            }
            i
        }
        for a in 0..vybrane.len() {
            for b in a + 1..vybrane.len() {
                if self.prekryvaju(&kusy[vybrane[a]].kluc, &kusy[vybrane[b]].kluc) {
                    let (ra, rb) = (koren(&mut rodic, a), koren(&mut rodic, b));
                    rodic[ra.max(rb)] = ra.min(rb);
                }
            }
        }
        let mut skupiny: Vec<Vec<usize>> = Vec::new();
        let mut skupina_korena: HashMap<usize, usize> = HashMap::new();
        for (a, &i) in vybrane.iter().enumerate() {
            let r = koren(&mut rodic, a);
            let s = *skupina_korena.entry(r).or_insert_with(|| {
                skupiny.push(Vec::new());
                skupiny.len() - 1
            });
            skupiny[s].push(i);
        }
        // výrez: podklad, na ňom kusy a skupiny (navzájom bez spoločných bodov – poradie nerozhoduje)
        let sirka = k.p.sirka;
        let mut vyrez = Platno::nove(v.x1 - v.x0, v.y1 - v.y0, 0);
        for y in v.y0..v.y1 {
            let r = (y - v.y0) * vyrez.sirka;
            vyrez.body[r..r + vyrez.sirka].copy_from_slice(&zaklad[y * sirka + v.x0..y * sirka + v.x1]);
        }
        for s in &skupiny {
            let kluc: Vec<K> = s.iter().map(|&i| kusy[i].kluc.clone()).collect();
            if !self.obrazce.contains_key(&kluc) {
                let o = self.nakresli(k, zaklad, kusy, s, kresli);
                self.vloz(kluc.clone(), o);
            }
            if let Some(o) = self.obrazce.get_mut(&kluc) {
                o.pouzity = self.kolo;
                o.do_vyrezu(&mut vyrez, v.x0, v.y0);
            }
        }
        self.uprac();
        vyrez
    }

    /// Rozsah obrazu kusu `i`, ak zasahuje do `r` (chýbajúci kus sa nakreslí, keď do `r` zasahuje jeho odhad).
    fn rozsah_kusu(
        &mut self,
        k: &mut Kreslic,
        zaklad: &[u32],
        kusy: &[Kandidat<K>],
        i: usize,
        r: &Rozsah,
        kresli: &mut dyn FnMut(&mut Kreslic, usize),
    ) -> Option<Rozsah> {
        let jeden = std::slice::from_ref(&kusy[i].kluc);
        let odhad = self.obrazce.get(jeden).map_or(kusy[i].odhad, |o| o.rozsah);
        if !odhad.prienik(r) {
            return None;
        }
        if !self.obrazce.contains_key(jeden) {
            let o = self.nakresli(k, zaklad, kusy, &[i], kresli);
            self.vloz(vec![kusy[i].kluc.clone()], o);
        }
        let o = self.obrazce.get_mut(jeden)?;
        o.pouzity = self.kolo;
        o.rozsah.prienik(r).then_some(o.rozsah)
    }

    /// Majú dva (už nakreslené) kusy spoločný zapísaný bod? Výsledok sa pamätá.
    fn prekryvaju(&mut self, a: &K, b: &K) -> bool {
        let par = (a.clone(), b.clone());
        if let Some(p) = self.prekryv.get(&par) {
            return *p;
        }
        let p = match (self.obrazce.get(std::slice::from_ref(a)), self.obrazce.get(std::slice::from_ref(b))) {
            (Some(oa), Some(ob)) => oa.prekryva(ob),
            _ => false,
        };
        self.prekryv.insert(par, p);
        p
    }

    fn vloz(&mut self, kluc: Vec<K>, o: Obrazec) {
        self.bajty += o.bajty();
        if let Some(stary) = self.obrazce.insert(kluc, o) {
            self.bajty -= stary.bajty();
        }
    }

    /// Nad limitom pamäte zahodí najdlhšie nepoužité obrazce (nie z tohto skladania).
    fn uprac(&mut self) {
        if self.prekryv.len() > 4096 {
            self.prekryv.clear();
        }
        if self.bajty <= LIMIT_BAJTOV {
            return;
        }
        let mut stare: Vec<(u64, Vec<K>)> = self
            .obrazce
            .iter()
            .filter(|(_, o)| o.pouzity < self.kolo)
            .map(|(k, o)| (o.pouzity, k.clone()))
            .collect();
        stare.sort_by_key(|(p, _)| *p);
        for (_, kluc) in stare {
            if self.bajty <= LIMIT_BAJTOV {
                break;
            }
            if let Some(o) = self.obrazce.remove(&kluc) {
                self.bajty -= o.bajty();
            }
        }
        self.prekryv.retain(|(a, b), _| {
            self.obrazce.contains_key(std::slice::from_ref(a))
                && self.obrazce.contains_key(std::slice::from_ref(b))
        });
    }

    /// Nakreslí kusy `cleny` (v poradí) na plátno so značkami, uloží zapísané body a značky obnoví.
    fn nakresli(
        &mut self,
        k: &mut Kreslic,
        zaklad: &[u32],
        kusy: &[Kandidat<K>],
        cleny: &[usize],
        kresli: &mut dyn FnMut(&mut Kreslic, usize),
    ) -> Obrazec {
        self.nakreslene += cleny.len();
        for &i in cleny {
            kresli(k, i);
        }
        let (w, h) = (k.p.sirka, k.p.vyska);
        let cele = Rozsah { x0: 0, y0: 0, x1: w, y1: h };
        let mut r = cleny.iter().map(|&i| kusy[i].odhad).reduce(|a, b| a.spoj(&b)).unwrap_or(cele);
        r = Rozsah { x0: r.x0.min(w), y0: r.y0.min(h), x1: r.x1.min(w), y1: r.y1.min(h) };
        let (mut o, na_okraji) = zachyt(&k.p, r);
        if na_okraji {
            // kus kreslí až po okraj odhadu – môže siahať ďalej: celé plátno
            o = zachyt(&k.p, cele).0;
        }
        let mut zac = 0usize;
        for &(y, x, n) in &o.useky {
            let (y, x, n) = (y as usize, x as usize, n as usize);
            let r = y * w + x..y * w + x + n;
            for (b, z) in k.p.body[r.clone()].iter_mut().zip(&zaklad[r]) {
                *b = z | ZNACKA;
            }
            zac += n;
        }
        debug_assert_eq!(zac, o.body.len());
        o.pouzity = self.kolo;
        o
    }
}

/// Zapísané body (bez značky) v obdĺžniku `r`; `true`, keď je zapísaný bod na okraji `r`, ktorý nie je okrajom plátna.
fn zachyt(p: &Platno, r: Rozsah) -> (Obrazec, bool) {
    let mut useky = Vec::new();
    let mut body = Vec::new();
    let mut rozsah = Rozsah { x0: usize::MAX, y0: usize::MAX, x1: 0, y1: 0 };
    let mut na_okraji = false;
    for y in r.y0..r.y1 {
        let riadok = &p.body[y * p.sirka..(y + 1) * p.sirka];
        let mut x = r.x0;
        while x < r.x1 {
            if riadok[x] & ZNACKA == ZNACKA {
                x += 1;
                continue;
            }
            let zac = x;
            while x < r.x1 && riadok[x] & ZNACKA != ZNACKA {
                x += 1;
            }
            useky.push((y as u32, zac as u32, (x - zac) as u32));
            body.extend_from_slice(&riadok[zac..x]);
            rozsah = Rozsah {
                x0: rozsah.x0.min(zac),
                y0: rozsah.y0.min(y),
                x1: rozsah.x1.max(x),
                y1: rozsah.y1.max(y + 1),
            };
            if (zac == r.x0 && r.x0 > 0) || (x == r.x1 && r.x1 < p.sirka) {
                na_okraji = true;
            }
            if (y == r.y0 && r.y0 > 0) || (y + 1 == r.y1 && r.y1 < p.vyska) {
                na_okraji = true;
            }
        }
    }
    if useky.is_empty() {
        rozsah = Rozsah { x0: 0, y0: 0, x1: 0, y1: 0 };
    }
    (Obrazec { rozsah, useky, body, pouzity: 0 }, na_okraji)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Dva kusy so spoločnými bodmi sa nakreslia spolu v poradí; výsledok = kreslenie celého obrazu.
    #[test]
    fn prekryv_a_poradie_bod_po_bode() {
        let pozadie = 0x203040;
        let kresli = |k: &mut Kreslic, i: usize| match i {
            0 => k.obdlznik_a(10.0, 10.0, 40.0, 30.0, 6.0, 0xFF0000, 160.0),
            1 => k.obdlznik_a(30.0, 20.0, 40.0, 30.0, 6.0, 0x00FF00, 160.0),
            _ => k.kruh(90.0, 60.0, 8.0, 0xFFFFFF),
        };
        let mut cely = Kreslic::novy(120.0, 80.0, 1.0, pozadie);
        for i in 0..3 {
            kresli(&mut cely, i);
        }
        let mut k = Kreslic::novy(120.0, 80.0, 1.0, pozadie);
        let zaklad = k.p.body.clone();
        let kusy: Vec<Kandidat<u8>> = (0..3)
            .map(|i| Kandidat { kluc: i as u8, odhad: Rozsah { x0: 0, y0: 0, x1: 120, y1: 80 } })
            .collect();
        let mut s = Skladanie::default();
        let v = Rozsah { x0: 0, y0: 0, x1: 120, y1: 80 };
        let mut f = |k: &mut Kreslic, i: usize| kresli(k, i);
        let vyrez = s.zloz(&mut k, &zaklad, &kusy, v, &mut f);
        assert_eq!(vyrez.body, cely.p.body);
        assert_eq!(s.nakreslene, 3 + 2, "kusy po jednom a skupina 0 + 1");
        // druhý raz všetko z pamäte
        let v2 = Rozsah { x0: 20, y0: 15, x1: 100, y1: 70 };
        let vyrez = s.zloz(&mut k, &zaklad, &kusy, v2, &mut f);
        assert_eq!(s.nakreslene, 0);
        for y in v2.y0..v2.y1 {
            assert_eq!(
                &vyrez.body[(y - v2.y0) * vyrez.sirka..(y - v2.y0 + 1) * vyrez.sirka],
                &cely.p.body[y * 120 + v2.x0..y * 120 + v2.x1]
            );
        }
        assert!(k.p.body.iter().zip(&zaklad).all(|(b, z)| *b == z | ZNACKA), "značky obnovené");
    }
}

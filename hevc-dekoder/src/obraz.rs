//! Obraz dekodéra: tri roviny vzoriek (Y, Cb, Cr) vo formáte 4:2:0 bez okrajov.
//!
//! Typ vzorky [`Vzorka`] určuje nadradený modul: `u8` pre 8 bitov (profil Main, [`crate::b8`]) a `u16` pre
//! 9–10 bitov (Main 10, [`crate::b16`]) – ten istý zdrojový text sa preloží dvakrát, 8-bitová cesta tak nič
//! nestráca (pamäť ani rýchlosť).
//!
//! Dekódovaný obraz ([`ObrazPasov`]) sa **zverejňuje po pásoch** (riadkoch CTB), hneď ako sú hotové aj filtre
//! v slučke. Ďalší obraz, ktorý ho má ako referenciu, môže bežať súčasne v inom vlákne: čítanie riadka pásu,
//! ktorý ešte nie je hotový, počká ([`OnceLock::wait`]) – nehotové vzorky sa teda nedajú prečítať, bez `unsafe`.

use std::sync::OnceLock;

/// Jedna vzorka obrazu (u8 pre 8 bitov, u16 pre Main 10) – určuje nadradený modul.
pub use super::Vzorka;

/// Zarovnanie kroku riadka v prvkoch – riadky začínajú na hranici 32 bajtov (rýchle vektorové čítanie, NEON).
const ZAROVNANIE: usize = 32;

/// Rovina vzoriek (aj len pás jej riadkov): riadok `y` (súradnica v celej rovine, `y0` ≤ y) začína na
/// `data[(y − y0) * krok]`, platných je `sirka` vzoriek. Celá rovina má `y0` = 0; pás riadkov CTB (súbežné
/// riadky, `hevc-riadky.md`) začína vyššie a `vyska` ostáva výška celej roviny (hranice pre predikciu).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rovina {
    pub data: Vec<Vzorka>,
    pub sirka: usize,
    pub vyska: usize,
    /// vzdialenosť začiatkov riadkov v prvkoch (≥ `sirka`)
    pub krok: usize,
    /// prvý uložený riadok (0 pre celú rovinu)
    pub y0: usize,
}

impl Rovina {
    /// Nová rovina vyplnená hodnotou `hodnota`.
    pub fn nova(sirka: usize, vyska: usize, hodnota: Vzorka) -> Rovina {
        let krok = sirka.div_ceil(ZAROVNANIE) * ZAROVNANIE;
        Rovina { data: vec![hodnota; krok * vyska], sirka, vyska, krok, y0: 0 }
    }

    /// Index vzorky (x, y) v `data`.
    #[inline(always)]
    pub fn i(&self, x: usize, y: usize) -> usize {
        (y - self.y0) * self.krok + x
    }

    /// Vzorka na súradniciach (x, y) – bez kontroly hraníc nad rámec indexovania.
    #[inline]
    pub fn vzorka(&self, x: usize, y: usize) -> Vzorka {
        self.data[self.i(x, y)]
    }

    /// Platné vzorky riadka `y`.
    #[inline]
    pub fn riadok(&self, y: usize) -> &[Vzorka] {
        let i = self.i(0, y);
        &self.data[i..i + self.sirka]
    }

    /// Rovina od bodu (x, y) po koniec – na zápis bloku (riadok i bloku je `[i * krok..]`).
    #[inline]
    pub fn od(&mut self, x: usize, y: usize) -> &mut [Vzorka] {
        let i = self.i(x, y);
        &mut self.data[i..]
    }
}

/// Riadky roviny z dvoch susedných pásov pracovného obrazu (`hevc-riadky.md`): riadok `y` < `dolny.y0` je
/// v páse `horny`, ostatné v `dolny`. Celá rovina (jeden pás) je `horny` = `dolny`.
#[derive(Debug, Clone, Copy)]
pub struct DvaPasy<'a> {
    pub horny: &'a Rovina,
    pub dolny: &'a Rovina,
}

impl<'a> DvaPasy<'a> {
    /// Jeden pás (celá rovina alebo posledný pás obrazu).
    pub fn jeden(r: &'a Rovina) -> DvaPasy<'a> {
        DvaPasy { horny: r, dolny: r }
    }

    /// Pás s riadkom `y`.
    #[inline(always)]
    pub fn rovina(&self, y: usize) -> &'a Rovina {
        if y < self.dolny.y0 { self.horny } else { self.dolny }
    }

    /// Platné vzorky riadka `y`.
    #[inline(always)]
    pub fn riadok(&self, y: usize) -> &'a [Vzorka] {
        self.rovina(y).riadok(y)
    }

    #[inline(always)]
    pub fn vzorka(&self, x: usize, y: usize) -> Vzorka {
        self.rovina(y).vzorka(x, y)
    }

    pub fn sirka(&self) -> usize {
        self.dolny.sirka
    }

    pub fn vyska(&self) -> usize {
        self.dolny.vyska
    }
}

/// Dekódovaný obraz 4:2:0: roviny Y, Cb, Cr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obraz {
    pub roviny: [Rovina; 3],
    /// BitDepthY a BitDepthC (Main 10 dovoľuje rôzne)
    pub bitova_hlbka: u32,
    pub bitova_hlbka_farby: u32,
}

impl Obraz {
    /// Nový obraz s rozmermi jasu `sirka` × `vyska` vyplnený strednou hodnotou 1 << (bitova_hlbka − 1)
    /// (to je aj obsah chýbajúceho referenčného obrazu podľa 8.3.3.2).
    pub fn novy(sirka: usize, vyska: usize) -> Obraz {
        Obraz::s_hlbkou(sirka, vyska, 8, 8)
    }

    /// Ako [`Obraz::novy`] s bitovou hĺbkou jasu `hlbka` a farby `hlbka_farby`.
    pub fn s_hlbkou(sirka: usize, vyska: usize, hlbka: u32, hlbka_farby: u32) -> Obraz {
        let (sy, sc) = ((1u32 << (hlbka - 1)) as Vzorka, (1u32 << (hlbka_farby - 1)) as Vzorka);
        Obraz {
            roviny: [
                Rovina::nova(sirka, vyska, sy),
                Rovina::nova(sirka / 2, vyska / 2, sc),
                Rovina::nova(sirka / 2, vyska / 2, sc),
            ],
            bitova_hlbka: hlbka,
            bitova_hlbka_farby: hlbka_farby,
        }
    }

    /// Prázdny obraz bez pamäte (zástupca pri presune rovín).
    pub fn prazdny() -> Obraz {
        let r = || Rovina { data: Vec::new(), sirka: 0, vyska: 0, krok: 0, y0: 0 };
        Obraz { roviny: [r(), r(), r()], bitova_hlbka: 8, bitova_hlbka_farby: 8 }
    }

    pub fn sirka(&self) -> usize {
        self.roviny[0].sirka
    }

    pub fn vyska(&self) -> usize {
        self.roviny[0].vyska
    }
}

/// Zdroj vzoriek referenčného obrazu pre interpoláciu: súvislá [`Rovina`] alebo rovina zverejňovaná po pásoch.
pub trait Zdroj {
    fn sirka(&self) -> usize;
    fn vyska(&self) -> usize;
    /// Platné vzorky riadka `y` (`y` < výška).
    fn riadok(&self, y: usize) -> &[Vzorka];
    /// Riadky `y … y + h − 1` v jednom kuse pamäte: (vzorky od začiatku riadka `y`, krok riadka), inak `None`.
    fn riadky(&self, y: usize, h: usize) -> Option<(&[Vzorka], usize)>;
    /// Zoznam riadkov od riadka `sy`: `riadky[j]` = vzorky od stĺpca `x` (`x` ≤ šírka) po koniec riadka
    /// Clip3(0, výška − 1, sy + j) – riadky nad a pod rovinou sú okrajové (8.5.3.3.3.2).
    #[inline]
    fn riadky_od<'a>(&'a self, sy: i32, x: usize, riadky: &mut [&'a [Vzorka]]) {
        let posledny = self.vyska() as i32 - 1;
        for (j, r) in riadky.iter_mut().enumerate() {
            *r = &self.riadok((sy + j as i32).clamp(0, posledny) as usize)[x..];
        }
    }
}

impl Zdroj for Rovina {
    #[inline]
    fn sirka(&self) -> usize {
        self.sirka
    }

    #[inline]
    fn vyska(&self) -> usize {
        self.vyska
    }

    #[inline]
    fn riadok(&self, y: usize) -> &[Vzorka] {
        Rovina::riadok(self, y)
    }

    #[inline]
    fn riadky(&self, y: usize, _h: usize) -> Option<(&[Vzorka], usize)> {
        Some((&self.data[self.i(0, y)..], self.krok))
    }
}

/// Rovina zverejňovaná po pásoch: pás `i` sú riadky `i * vyska_pasu …` (posledný môže byť nižší), každý pás sa
/// zapíše práve raz celý a potom sa už len číta. Krok riadka = šírka.
pub struct RovinaPasov {
    pub sirka: usize,
    pub vyska: usize,
    pub vyska_pasu: usize,
    pasy: Vec<OnceLock<PasVzoriek>>,
}

/// Vzorky jedného zverejneného pásu: riadok y pásu začína na `od + y·krok`. Pás zverejnený priamo z pracovného
/// pásu (predvolené od 5. 12., dovtedy pokus v4) má navrchu okraj a krok pracovného obrazu; po uvoľnení obrazu sa jeho
/// pamäť vráti do [`ZASOBA_PASOV`].
#[derive(Debug)]
struct PasVzoriek {
    data: Vec<Vzorka>,
    od: usize,
    krok: usize,
    recyklovat: bool,
}

/// Pamäť pásov uvoľnených obrazov (predvolené od 5. 12.) – nový pracovný pás si ju vezme namiesto novej (nevynulovanej
/// znova) pamäte. Najviac [`ZASOBA_NAJVIAC`] kusov.
static ZASOBA_PASOV: std::sync::Mutex<Vec<Vec<Vzorka>>> = std::sync::Mutex::new(Vec::new());
const ZASOBA_NAJVIAC: usize = 192;

/// Pamäť pre pracovný pás s aspoň `n` prvkami zo zásoby (ak tam je), inak `None`.
pub fn pamat_zo_zasoby(n: usize) -> Option<Vec<Vzorka>> {
    let mut z = ZASOBA_PASOV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let i = z.iter().rposition(|v| v.capacity() >= n)?;
    Some(z.swap_remove(i))
}

impl Drop for RovinaPasov {
    fn drop(&mut self) {
        let mut vratit: Vec<Vec<Vzorka>> = self
            .pasy
            .iter_mut()
            .filter_map(OnceLock::take)
            .filter(|p| p.recyklovat)
            .map(|p| p.data)
            .collect();
        if vratit.is_empty() {
            return;
        }
        let mut z = ZASOBA_PASOV.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let volne = ZASOBA_NAJVIAC.saturating_sub(z.len());
        vratit.truncate(volne);
        z.append(&mut vratit);
    }
}

impl std::fmt::Debug for RovinaPasov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hotove = self.pasy.iter().filter(|p| p.get().is_some()).count();
        write!(f, "RovinaPasov {}×{}, pásy {}/{}", self.sirka, self.vyska, hotove, self.pasy.len())
    }
}

impl RovinaPasov {
    pub fn nova(sirka: usize, vyska: usize, vyska_pasu: usize) -> RovinaPasov {
        let vyska_pasu = vyska_pasu.max(1);
        let n = vyska.div_ceil(vyska_pasu);
        RovinaPasov { sirka, vyska, vyska_pasu, pasy: (0..n).map(|_| OnceLock::new()).collect() }
    }

    pub fn pocet_pasov(&self) -> usize {
        self.pasy.len()
    }

    /// Riadky pásu `i`.
    pub fn riadky_pasu(&self, i: usize) -> std::ops::Range<usize> {
        let od = i * self.vyska_pasu;
        od..(od + self.vyska_pasu).min(self.vyska)
    }

    /// Zverejní pás `i` (riadky za sebou, krok = šírka). Druhé zverejnenie toho istého pásu sa ignoruje.
    pub fn zverejni(&self, i: usize, data: Box<[Vzorka]>) {
        debug_assert_eq!(data.len(), self.riadky_pasu(i).len() * self.sirka, "HEVC: zlý rozmer pásu");
        let krok = self.sirka;
        let _ = self.pasy[i].set(PasVzoriek { data: data.into_vec(), od: 0, krok, recyklovat: false });
    }

    /// Zverejní pás `i` priamo z pamäte pracovného pásu (predvolené od 5. 12.): riadok y pásu začína na `od + y·krok`;
    /// po uvoľnení obrazu sa pamäť vráti do zásoby.
    pub fn zverejni_z_pasu(&self, i: usize, data: Vec<Vzorka>, od: usize, krok: usize) {
        debug_assert!(krok >= self.sirka, "HEVC: krok pásu menší ako šírka");
        debug_assert!(
            od + (self.riadky_pasu(i).len() - 1) * krok + self.sirka <= data.len(),
            "HEVC: zlý rozmer pásu"
        );
        let _ = self.pasy[i].set(PasVzoriek { data, od, krok, recyklovat: true });
    }

    pub fn je_zverejneny(&self, i: usize) -> bool {
        self.pasy[i].get().is_some()
    }

    /// Vzorky pásu `i` od jeho prvého riadka a krok riadkov – počká, kým nie je zverejnený.
    #[inline]
    pub fn pas(&self, i: usize) -> (&[Vzorka], usize) {
        let p = self.pas_vzoriek(i);
        (&p.data[p.od..], p.krok)
    }

    #[inline]
    fn pas_vzoriek(&self, i: usize) -> &PasVzoriek {
        match self.pasy[i].get() {
            Some(p) => p,
            None => {
                let _m = crate::etapy::meraj(crate::etapy::Etapa::CakanieRef);
                self.pasy[i].wait()
            }
        }
    }

    /// Doplní nezverejnené pásy hodnotou `hodnota` (obraz s chybou – nikto nesmie čakať naveky).
    pub fn dopln(&self, hodnota: Vzorka) {
        for i in 0..self.pasy.len() {
            if !self.je_zverejneny(i) {
                self.zverejni(i, vec![hodnota; self.riadky_pasu(i).len() * self.sirka].into_boxed_slice());
            }
        }
    }
}

impl Zdroj for RovinaPasov {
    #[inline]
    fn sirka(&self) -> usize {
        self.sirka
    }

    #[inline]
    fn vyska(&self) -> usize {
        self.vyska
    }

    #[inline]
    fn riadok(&self, y: usize) -> &[Vzorka] {
        let i = y / self.vyska_pasu;
        let p = self.pas_vzoriek(i);
        let od = p.od + (y - i * self.vyska_pasu) * p.krok;
        &p.data[od..od + self.sirka]
    }

    #[inline]
    fn riadky(&self, y: usize, h: usize) -> Option<(&[Vzorka], usize)> {
        let i = y / self.vyska_pasu;
        if (y + h.max(1) - 1) / self.vyska_pasu != i {
            return None;
        }
        let p = self.pas_vzoriek(i);
        Some((&p.data[p.od + (y - i * self.vyska_pasu) * p.krok..], p.krok))
    }

    /// Pás sa vyhľadá (a prípadne počká) len pri prechode do ďalšieho pásu, nie pre každý riadok.
    #[inline]
    fn riadky_od<'a>(&'a self, sy: i32, x: usize, riadky: &mut [&'a [Vzorka]]) {
        let posledny = self.vyska as i32 - 1;
        let (mut pas, mut krok, mut od, mut po): (&[Vzorka], usize, usize, usize) = (&[], 0, 0, 0);
        for (j, r) in riadky.iter_mut().enumerate() {
            let y = (sy + j as i32).clamp(0, posledny) as usize;
            if y < od || y >= po {
                let i = y / self.vyska_pasu;
                let p = self.pas_vzoriek(i);
                (pas, krok, od, po) =
                    (&p.data[p.od..], p.krok, i * self.vyska_pasu, (i + 1) * self.vyska_pasu);
            }
            let z = (y - od) * krok;
            *r = &pas[z + x..z + self.sirka];
        }
    }
}

/// Dekódovaný obraz 4:2:0 zverejňovaný po pásoch (riadkoch CTB) – referencia pre ďalšie obrazy aj výstup.
#[derive(Debug)]
pub struct ObrazPasov {
    pub roviny: [RovinaPasov; 3],
    pub bitova_hlbka: u32,
    pub bitova_hlbka_farby: u32,
}

impl ObrazPasov {
    /// Prázdny obraz `sirka` × `vyska` s pásmi výšky `vyska_pasu` (jas; farba polovičná).
    pub fn novy(sirka: usize, vyska: usize, vyska_pasu: usize) -> ObrazPasov {
        let f = || RovinaPasov::nova(sirka / 2, vyska / 2, vyska_pasu / 2);
        ObrazPasov {
            roviny: [RovinaPasov::nova(sirka, vyska, vyska_pasu), f(), f()],
            bitova_hlbka: 8,
            bitova_hlbka_farby: 8,
        }
    }

    /// Celý hotový obraz zo súvislého obrazu (napr. chýbajúci referenčný obraz).
    pub fn z_obrazu(o: &Obraz) -> ObrazPasov {
        let v = o.vyska().max(1);
        let mut p = ObrazPasov::novy(o.sirka(), o.vyska(), v);
        (p.bitova_hlbka, p.bitova_hlbka_farby) = (o.bitova_hlbka, o.bitova_hlbka_farby);
        for c in 0..3 {
            p.zverejni_z(c, 0, DvaPasy::jeden(&o.roviny[c]));
        }
        p
    }

    /// Zverejní pás `i` roviny `c` skopírovaním riadkov z rovnako širokej roviny `zdroj` (aj z dvoch pásov
    /// pracovného obrazu).
    pub fn zverejni_z(&self, c: usize, i: usize, zdroj: DvaPasy<'_>) {
        let r = &self.roviny[c];
        if i >= r.pocet_pasov() {
            return;
        }
        let mut d = Vec::with_capacity(r.riadky_pasu(i).len() * r.sirka);
        for y in r.riadky_pasu(i) {
            d.extend_from_slice(&zdroj.riadok(y)[..r.sirka]);
        }
        r.zverejni(i, d.into_boxed_slice());
    }

    pub fn sirka(&self) -> usize {
        self.roviny[0].sirka
    }

    pub fn vyska(&self) -> usize {
        self.roviny[0].vyska
    }

    /// Doplní nezverejnené pásy strednou hodnotou.
    pub fn dopln(&self) {
        for (c, r) in self.roviny.iter().enumerate() {
            let h = if c == 0 { self.bitova_hlbka } else { self.bitova_hlbka_farby };
            r.dopln((1u32 << (h - 1)) as Vzorka);
        }
    }

    /// Je zverejnený celý obraz?
    pub fn je_hotovy(&self) -> bool {
        self.roviny.iter().all(|r| (0..r.pocet_pasov()).all(|i| r.je_zverejneny(i)))
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn rozmery_a_zarovnanie() {
        let o = Obraz::novy(1920, 1080);
        assert_eq!((o.sirka(), o.vyska()), (1920, 1080));
        assert_eq!((o.roviny[1].sirka, o.roviny[1].vyska), (960, 540));
        assert_eq!(o.roviny[0].krok % ZAROVNANIE, 0);
        let r = Rovina::nova(100, 3, 7);
        assert_eq!(r.krok, 128);
        assert_eq!(r.riadok(2).len(), 100);
        assert_eq!(r.vzorka(99, 2), 7);
    }

    #[test]
    // wasm32-wasip1 nemá vlákna (skúška čaká na pás z iného vlákna)
    #[cfg_attr(target_os = "wasi", ignore)]
    fn obraz_po_pasoch() {
        let mut o = Obraz::novy(48, 40);
        for (i, v) in o.roviny[0].data.iter_mut().enumerate() {
            *v = (i % 251) as u8;
        }
        let p = ObrazPasov::novy(48, 40, 16);
        assert_eq!(p.roviny[0].pocet_pasov(), 3);
        assert_eq!(p.roviny[0].riadky_pasu(2), 32..40);
        assert_eq!(p.roviny[1].riadky_pasu(2), 16..20);
        let (jas, ostatne) = (&p.roviny[0], &o.roviny[0]);
        for i in 0..3 {
            p.zverejni_z(0, i, DvaPasy::jeden(ostatne));
        }
        assert!(!p.je_hotovy());
        for y in 0..40 {
            assert_eq!(Zdroj::riadok(jas, y), ostatne.riadok(y));
        }
        assert!(jas.riadky(10, 6).is_some() && jas.riadky(10, 7).is_none());
        let (d, k) = jas.riadky(17, 4).unwrap();
        assert_eq!(&d[3 * k..3 * k + 48], ostatne.riadok(20));
        p.dopln();
        assert!(p.je_hotovy());
        assert_eq!(Zdroj::riadok(&p.roviny[2], 19)[0], 128);
        // čakanie v inom vlákne na pás, ktorý sa zverejní neskôr
        let p = std::sync::Arc::new(ObrazPasov::novy(16, 16, 8));
        let q = p.clone();
        let citac = std::thread::spawn(move || Zdroj::riadok(&q.roviny[0], 12)[5]);
        std::thread::sleep(std::time::Duration::from_millis(20));
        p.roviny[0].zverejni(1, vec![9; 16 * 8].into_boxed_slice());
        assert_eq!(citac.join().unwrap(), 9);
    }
}

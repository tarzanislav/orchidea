// SPDX-License-Identifier: Apache-2.0
//! Rez obrazu: makrobloky, vektory a koeficienty (H.262, 6.2.4 až 6.2.6 a 7.2 až 7.6).

use crate::bity::Bity;
use crate::hlavicky::{Cast, Druh, HlavickaObrazu, Sekvencia};
use crate::obraz::Snimka;
use crate::pohyb::{Blok, Predloha, predikuj};
use crate::tabulky::{
    self as t, CIKCAK, INTRA, KOEFICIENTY, KVANT, Koeficienty, NELINEARNE, PRE_POLIA, TABULKY, VPRED, VZAD,
};
use crate::transformacia::spatna;

/// Poškodený rez: čo z neho chýba, sa doplní z predošlého obrazu.
#[derive(Debug, PartialEq, Eq)]
pub struct Poskodeny;
type Vysledok<T> = Result<T, Poskodeny>;

/// Čo majú rezy jedného obrazu spoločné.
pub struct Kontext<'a> {
    pub s: &'a Sekvencia,
    pub h: &'a HlavickaObrazu,
    /// predošlá a nasledujúca predloha
    pub predlohy: [Option<&'a Snimka>; 2],
    /// druhé pole snímky; prvé je už hotové a smie byť predlohou
    pub druhe_pole: bool,
    /// makroblokov na riadok a riadkov v kódovanej časti
    pub mb: (usize, usize),
}

/// Makroblok ako súvislá pamäť: jas 16 × 16, potom dve farby 8 × 8.
type Makroblok = [u8; 384];
/// Začiatok roviny a krok riadkov v makrobloku.
const ROVINY: [(usize, usize); 3] = [(0, 16), (256, 8), (320, 8)];

/// Druh predikcie pohybu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Predikcia {
    /// celý makroblok jedným vektorom: v snímke zo snímky, v poli z poľa
    Jeden,
    /// dva vektory: v snímke pre každé pole, v poli pre hornú a dolnú polovicu
    Dva,
    /// spriemerovanie oboch polí s odvodeným vektorom
    Dual,
}

#[derive(Debug, Clone, Copy)]
struct Pohyb {
    /// [`VPRED`] a [`VZAD`]
    smery: u8,
    druh: Predikcia,
    /// vektory[ktorý][smer]
    vektory: [[[i32; 2]; 2]; 2],
    /// ktoré pole predlohy
    pole: [[usize; 2]; 2],
    /// oprava odvodeného vektora
    oprava: [i32; 2],
}

struct Rez<'a, 'b> {
    k: &'a Kontext<'a>,
    b: Bity<'b>,
    /// krok kvantovania
    krok: i32,
    dc: [i32; 3],
    /// predpovede vektorov [ktorý][smer][os]; zvislé v riadkoch snímky
    pmv: [[[i32; 2]; 2]; 2],
    /// smery posledného makrobloku; preskočený v obraze B ich prevezme
    smery: u8,
}

impl Kontext<'_> {
    fn parita(&self) -> usize {
        if let Cast::Pole(p) = self.h.cast { p } else { 0 }
    }

    /// Predloha, v ktorej sa hľadá pole `pole`. Druhé pole snímky P berie opačné pole z tej istej snímky.
    fn predloha<'c>(&'c self, s: &'c Snimka, smer: usize, pole: Option<usize>) -> &'c Snimka {
        let vlastna = self.druhe_pole && self.h.druh == Druh::P && pole.is_some_and(|p| p != self.parita());
        if vlastna { s } else { self.predlohy[smer].unwrap_or(s) }
    }

    /// Vektor na pole opačnej parity pri dual prime; `pole` je pole, ktoré sa predpovedá (7.6.3.6).
    fn odvodeny(&self, v: [i32; 2], oprava: [i32; 2], pole: usize) -> [i32; 2] {
        let nasobok = if self.h.pole() || (pole == 0) == self.h.horne_skor { 1 } else { 3 };
        // polovica zaokrúhlená od nuly
        let pol = |x: i32| (x + i32::from(x > 0)) >> 1;
        let posun = if pole == 0 { -1 } else { 1 };
        [pol(v[0] * nasobok) + oprava[0], pol(v[1] * nasobok) + posun + oprava[1]]
    }

    fn predikcia(&self, s: &Snimka, p: &Pohyb, (mx, my): (usize, usize), von: &mut Makroblok) {
        let mut druha = false;
        for smer in 0..2 {
            if p.smery & [VPRED, VZAD][smer] == 0 {
                continue;
            }
            let mut daj = |riadok: usize, skok: usize, vyska, y, pole, vektor, spriemeruj| {
                let r = self.predloha(s, smer, pole);
                self.casti(r, von, (riadok, skok, vyska), (mx, y), pole, vektor, spriemeruj);
            };
            let v = |i: usize| p.vektory[i][smer];
            match (p.druh, self.h.pole()) {
                (Predikcia::Jeden, false) => daj(0, 1, 16, my * 16, None, v(0), druha),
                (Predikcia::Jeden, true) => daj(0, 1, 16, my * 16, Some(p.pole[0][smer]), v(0), druha),
                (Predikcia::Dva, false) => {
                    for i in 0..2 {
                        daj(i, 2, 8, my * 8, Some(p.pole[i][smer]), v(i), druha);
                    }
                }
                (Predikcia::Dva, true) => {
                    for i in 0..2 {
                        daj(8 * i, 1, 8, my * 16 + 8 * i, Some(p.pole[i][smer]), v(i), druha);
                    }
                }
                (Predikcia::Dual, false) => {
                    for i in 0..2 {
                        daj(i, 2, 8, my * 8, Some(i), v(0), false);
                        daj(i, 2, 8, my * 8, Some(1 - i), self.odvodeny(v(0), p.oprava, i), true);
                    }
                }
                (Predikcia::Dual, true) => {
                    let i = self.parita();
                    daj(0, 1, 16, my * 16, Some(i), v(0), false);
                    daj(0, 1, 16, my * 16, Some(1 - i), self.odvodeny(v(0), p.oprava, i), true);
                }
            }
            druha = true;
        }
    }

    /// Jas aj farby jedného obdĺžnika. `riadok`, `skok`, `vyska` = kam v makrobloku, `y` = riadok jasu v predlohe.
    #[allow(clippy::too_many_arguments)]
    fn casti(
        &self,
        r: &Snimka,
        von: &mut Makroblok,
        (riadok, skok, vyska): (usize, usize, usize),
        (mx, y): (usize, usize),
        pole: Option<usize>,
        vektor: [i32; 2],
        spriemeruj: bool,
    ) {
        for (i, (od, krok)) in ROVINY.into_iter().enumerate() {
            // farba má polovičné rozmery; v makrobloku začína na riadku polovice, len pole začína rovnako
            let (d, zaciatok) =
                if i == 0 { (1, riadok) } else { (2, if skok == 2 { riadok } else { riadok / 2 }) };
            let b = Blok {
                x: mx * 16 / d,
                y: y / d,
                sirka: 16 / d,
                vyska: vyska / d,
                vektor: vektor.map(|v| v / d as i32),
                nadol: false,
            };
            let p = Predloha { rovina: &r.0[i], pole };
            predikuj(p, b, &mut von[od + zaciatok * krok..], krok * skok, spriemeruj);
        }
    }

    /// Prenesie makroblok do obrazu.
    fn uloz(&self, s: &mut Snimka, (mx, my): (usize, usize), m: &Makroblok) {
        let (prvy, skok) = if let Cast::Pole(p) = self.h.cast { (p, 2) } else { (0, 1) };
        for ((od, krok), r) in ROVINY.into_iter().zip(&mut s.0) {
            for (i, z) in m[od..od + krok * krok].chunks_exact(krok).enumerate() {
                let c = (prvy + skok * (my * krok + i)) * r.sirka + mx * krok;
                r.v[c..c + krok].copy_from_slice(z);
            }
        }
    }

    /// Predikcia z toho istého miesta predošlého obrazu.
    fn bez_pohybu(&self) -> Pohyb {
        Pohyb {
            smery: VPRED,
            druh: Predikcia::Jeden,
            vektory: [[[0; 2]; 2]; 2],
            pole: [[self.parita(); 2]; 2],
            oprava: [0; 2],
        }
    }

    /// Chýbajúci makroblok nahradí tým, čo na jeho mieste bolo predtým.
    pub fn nahrad(&self, s: &mut Snimka, miesto: (usize, usize)) {
        let mut m = [0; 384];
        self.predikcia(s, &self.bez_pohybu(), miesto, &mut m);
        self.uloz(s, miesto, &m);
    }

    /// Dekóduje rez so začiatočným kódom `kod` (1 až 175); v `hotove` označí jeho makrobloky.
    pub fn rez(&self, kod: u8, d: &[u8], s: &mut Snimka, hotove: &mut [bool]) -> Vysledok<()> {
        let mut b = Bity::nove(d);
        let vyssie = if self.s.vyska > 2_800 { b.citaj(3) as usize } else { 0 };
        let riadok = (vyssie << 7) + usize::from(kod) - 1;
        let krok = self.krok(b.citaj(5));
        while b.bit() {
            b.posun(8);
        }
        let mut r = Rez { k: self, b, krok, dc: [0; 3], pmv: [[[0; 2]; 2]; 2], smery: 0 };
        r.obnov_dc();
        r.makrobloky(riadok * self.mb.0, s, hotove)
    }

    fn krok(&self, kod: u32) -> i32 {
        if self.h.nelinearny_krok { NELINEARNE[kod as usize].into() } else { 2 * kod.cast_signed() }
    }
}

impl Rez<'_, '_> {
    fn obnov_dc(&mut self) {
        self.dc = [128 << self.k.h.presnost_dc; 3];
    }

    fn makrobloky(&mut self, zaciatok: usize, s: &mut Snimka, hotove: &mut [bool]) -> Vysledok<()> {
        let sirka = self.k.mb.0;
        let mut m = [0; 384];
        // prvý prírastok hovorí, kde v riadku rez začína
        let mut a = zaciatok + self.prirastok()? - 1;
        loop {
            let hotovy = hotove.get_mut(a).ok_or(Poskodeny)?;
            self.makroblok(s, (a % sirka, a / sirka), &mut m)?;
            *hotovy = true;
            if self.b.za_koncom() {
                return Err(Poskodeny);
            }
            if self.b.pozri(23) == 0 {
                return Ok(());
            }
            let dalsi = a + self.prirastok()?;
            for a in a + 1..dalsi {
                let hotovy = hotove.get_mut(a).ok_or(Poskodeny)?;
                self.preskoceny(s, (a % sirka, a / sirka), &mut m)?;
                *hotovy = true;
            }
            a = dalsi;
        }
    }

    fn prirastok(&mut self) -> Vysledok<usize> {
        let mut spolu = 0;
        loop {
            match TABULKY.adresa.citaj(&mut self.b).ok_or(Poskodeny)? {
                t::PRESKOK => spolu += 33,
                t::VYPLN => {}
                n => return Ok(spolu + usize::from(n)),
            }
            if self.b.za_koncom() {
                return Err(Poskodeny);
            }
        }
    }

    fn preskoceny(&mut self, s: &mut Snimka, miesto: (usize, usize), m: &mut Makroblok) -> Vysledok<()> {
        self.obnov_dc();
        let mut p = self.k.bez_pohybu();
        match self.k.h.druh {
            Druh::P => self.pmv = [[[0; 2]; 2]; 2],
            Druh::B if self.smery != 0 => {
                p.smery = self.smery;
                p.vektory = self.pmv.map(|v| self.v_polbodoch(v));
            }
            _ => return Err(Poskodeny),
        }
        self.k.predikcia(s, &p, miesto, m);
        self.k.uloz(s, miesto, m);
        Ok(())
    }

    /// MPEG-1 smie mať vektory v celých bodoch.
    fn v_polbodoch(&self, v: [[i32; 2]; 2]) -> [[i32; 2]; 2] {
        std::array::from_fn(|smer| v[smer].map(|x| x << u32::from(self.k.h.cele_body[smer])))
    }

    fn makroblok(&mut self, s: &mut Snimka, miesto: (usize, usize), m: &mut Makroblok) -> Vysledok<()> {
        let h = self.k.h;
        let druh = TABULKY.druh[h.druh as usize].citaj(&mut self.b).ok_or(Poskodeny)?;
        let intra = druh & INTRA != 0;
        let mut p = self.k.bez_pohybu();
        p.smery = druh & (VPRED | VZAD);
        let mut druh_pohybu = if h.pole() { 1 } else { 2 };
        if p.smery != 0 && !(h.cast == Cast::Snimka && h.len_snimkove) {
            druh_pohybu = self.b.citaj(2);
        }
        let po_poliach =
            h.cast == Cast::Snimka && !h.len_snimkove && druh & (INTRA | KOEFICIENTY) != 0 && self.b.bit();
        if druh & KVANT != 0 {
            self.krok = self.k.krok(self.b.citaj(5));
        }
        if intra && h.vektory_intra {
            // vektor pre prípad straty; tu len udržiava predpoveď
            let mut skryty = p;
            skryty.smery = VPRED;
            self.vektory(&mut skryty, if h.pole() { 1 } else { 2 })?;
            self.b.posun(1);
        } else if intra || (p.smery == 0 && h.druh == Druh::P) {
            self.pmv = [[[0; 2]; 2]; 2];
        } else {
            self.vektory(&mut p, druh_pohybu)?;
        }
        if intra {
            self.smery = 0;
        } else {
            if p.smery == 0 {
                p.smery = VPRED;
            }
            self.smery = p.smery;
            self.k.predikcia(s, &p, miesto, m);
            self.obnov_dc();
        }
        let bloky = match (intra, druh & KOEFICIENTY != 0) {
            (true, _) => 63,
            (_, true) => TABULKY.bloky.citaj(&mut self.b).filter(|b| *b != 0).ok_or(Poskodeny)?,
            _ => 0,
        };
        for i in 0..6 {
            if bloky & (32 >> i) == 0 {
                continue;
            }
            let ciel = match i {
                0..4 if po_poliach => (i % 2 * 8 + i / 2 * 16, 32),
                0..4 => (i % 2 * 8 + i / 2 * 128, 16),
                _ => (ROVINY[i - 3].0, 8),
            };
            if intra {
                let k = self.blok_intra(i.saturating_sub(3))?;
                zapis(m, ciel, &k, |_, v| v);
            } else {
                let k = self.blok_rozdielu()?;
                zapis(m, ciel, &k, |c, v| i16::from(c) + v);
            }
        }
        self.k.uloz(s, miesto, m);
        Ok(())
    }

    /// Vektory makrobloku podľa druhu pohybu z toku (tabuľky 6-17 a 6-18).
    fn vektory(&mut self, p: &mut Pohyb, druh_pohybu: u32) -> Vysledok<()> {
        let v_poli = self.k.h.pole();
        p.druh = match (druh_pohybu, v_poli) {
            (1, true) | (2, false) => Predikcia::Jeden,
            (1, false) | (2, true) => Predikcia::Dva,
            (3, _) if p.smery == VPRED => Predikcia::Dual,
            _ => return Err(Poskodeny),
        };
        // vektor na pole v snímke má zvislú zložku v riadkoch poľa
        let pole_v_snimke = !v_poli && p.druh != Predikcia::Jeden;
        for smer in 0..2 {
            if p.smery & [VPRED, VZAD][smer] == 0 {
                continue;
            }
            for i in 0..if p.druh == Predikcia::Dva { 2 } else { 1 } {
                if p.druh == Predikcia::Dva || (v_poli && p.druh == Predikcia::Jeden) {
                    p.pole[i][smer] = self.b.citaj(1) as usize;
                }
                for os in 0..2 {
                    let zvislo = pole_v_snimke && os == 1;
                    let v = self.zlozka(self.pmv[i][smer][os] >> u32::from(zvislo), self.k.h.f[smer][os])?;
                    self.pmv[i][smer][os] = v << u32::from(zvislo);
                    p.vektory[i][smer][os] = v;
                    if p.druh == Predikcia::Dual && self.b.bit() {
                        p.oprava[os] = if self.b.bit() { -1 } else { 1 };
                    }
                }
            }
            if p.druh != Predikcia::Dva {
                self.pmv[1][smer] = self.pmv[0][smer];
            }
        }
        p.vektory = p.vektory.map(|v| self.v_polbodoch(v));
        Ok(())
    }

    /// Jedna zložka vektora (7.6.3.1).
    fn zlozka(&mut self, predpoved: i32, f: u8) -> Vysledok<i32> {
        if !(1..=9).contains(&f) {
            return Err(Poskodeny);
        }
        let velkost = i32::from(TABULKY.vektor.citaj(&mut self.b).ok_or(Poskodeny)?);
        if velkost == 0 {
            return Ok(predpoved);
        }
        let zaporna = self.b.bit();
        let r = u32::from(f) - 1;
        let zvysok = if r > 0 { self.b.citaj(r).cast_signed() } else { 0 };
        let zmena = ((velkost - 1) << r) + zvysok + 1;
        let v = predpoved + if zaporna { -zmena } else { zmena };
        // rozsah je kruhový
        let pol = 16 << r;
        Ok((v + pol).rem_euclid(2 * pol) - pol)
    }

    fn blok_intra(&mut self, zlozka: usize) -> Vysledok<[i16; 64]> {
        let h = self.k.h;
        let n = u32::from(TABULKY.velkost[zlozka.min(1)].citaj(&mut self.b).ok_or(Poskodeny)?);
        if n > 0 {
            let v = self.b.citaj(n).cast_signed();
            self.dc[zlozka] += if v >> (n - 1) == 1 { v } else { v + 1 - (1 << n) };
        }
        let mut k = [0; 64];
        k[0] = (self.dc[zlozka] << (3 - h.presnost_dc)).clamp(-2_048, 2_047) as i16;
        let tabulka = &TABULKY.koeficienty[usize::from(h.tabulka1)];
        self.koeficienty(&mut k, 1, tabulka, true)?;
        Ok(k)
    }

    fn blok_rozdielu(&mut self) -> Vysledok<[i16; 64]> {
        let mut k = [0; 64];
        let mut od = 0;
        // prvý koeficient (0, ±1) má skrátený kód, lebo prázdny blok sa neposiela
        if self.b.pozri(1) == 1 {
            let zaporny = self.b.citaj(2) == 3;
            self.uloz_koeficient(&mut k, 0, if zaporny { -1 } else { 1 }, false);
            od = 1;
        }
        self.koeficienty(&mut k, od, &TABULKY.koeficienty[0], false)?;
        Ok(k)
    }

    #[inline(always)]
    fn uloz_koeficient(&self, k: &mut [i16; 64], i: usize, velkost: i32, intra: bool) {
        let h = self.k.h;
        let miesto = usize::from(if h.ine_poradie { PRE_POLIA } else { CIKCAK }[i & 63]);
        let vaha = i32::from(self.k.s.matice[usize::from(!intra)][miesto]) * self.krok;
        let mut v = if intra { velkost * vaha / 16 } else { (2 * velkost + velkost.signum()) * vaha / 32 };
        if self.k.s.mpeg1 && v & 1 == 0 {
            v -= v.signum();
        }
        k[miesto] = v.clamp(-2_048, 2_047) as i16;
    }

    fn koeficienty(&mut self, k: &mut [i16; 64], od: usize, tab: &Koeficienty, intra: bool) -> Vysledok<()> {
        let mut i = od;
        loop {
            let z = tab.najdi(self.b.pozri(16));
            self.b.posun(z.dlzka.into());
            let (nul, velkost) = match (z.velkost, z.nul) {
                (0, t::KONIEC) => break,
                (0, t::INAK) => self.volny_koeficient()?,
                (0, _) => return Err(Poskodeny),
                (v, nul) => (nul.into(), if self.b.bit() { -i32::from(v) } else { i32::from(v) }),
            };
            i += nul;
            if i > 63 {
                return Err(Poskodeny);
            }
            self.uloz_koeficient(k, i, velkost, intra);
            i += 1;
        }
        if !self.k.s.mpeg1 && k.iter().fold(0, |a, v| a ^ v) & 1 == 0 {
            // párny súčet: dekodéry s inou presnosťou by sa inak časom rozišli (7.4.4)
            k[63] ^= 1;
        }
        Ok(())
    }

    /// Koeficient mimo tabuľky (B.16).
    fn volny_koeficient(&mut self) -> Vysledok<(usize, i32)> {
        let nul = self.b.citaj(6) as usize;
        let v = if !self.k.s.mpeg1 {
            self.b.so_znamienkom(12)
        } else {
            match self.b.so_znamienkom(8) {
                0 => self.b.citaj(8).cast_signed(),
                -128 => self.b.citaj(8).cast_signed() - 256,
                v => v,
            }
        };
        if v == 0 { Err(Poskodeny) } else { Ok((nul, v)) }
    }
}

/// Transformuje blok a zapíše ho na miesto v makrobloku.
#[inline(always)]
fn zapis(m: &mut Makroblok, (od, krok): (usize, usize), k: &[i16; 64], f: impl Fn(u8, i16) -> i16) {
    let v = spatna(k);
    for (r, z) in m[od..].chunks_mut(krok).zip(v.as_chunks::<8>().0) {
        if let Some(c) = r.first_chunk_mut::<8>() {
            *c = std::array::from_fn(|i| f(c[i], z[i]).clamp(0, 255) as u8);
        }
    }
}

// SPDX-License-Identifier: Apache-2.0
//! Makrobloky obrazu (ISO/IEC 14496-2, 6.2.6 až 6.2.8 a 7.4 až 7.7): druh, vektory, predpoveď DC a AC, koeficienty.

use crate::gmc::Gmc;
use crate::hlavicky::{Druh, HlavickaObrazu, Tok, rozdiel};
use crate::pohyb::stvrtbody;
use crate::tabulky::{Koeficienty, TABULKY, VODOROVNE, VYPLN};
use orchidea_mpeg2_dekoder::obraz::Snimka;
use orchidea_mpeg2_dekoder::spolocne::{Bity, Blok, CIKCAK, PRE_POLIA, Predloha, predikuj, spatna_nahor};

/// Poškodená časť obrazu: čo z nej chýba, sa doplní z predošlého obrazu.
#[derive(Debug, PartialEq, Eq)]
pub struct Poskodeny;
type Vysledok<T> = Result<T, Poskodeny>;

/// Vektor (vodorovne, zvislo) v polbodoch alebo štvrťbodoch.
type Vektor = [i32; 2];

/// Makroblok ako súvislá pamäť: jas 16 × 16, potom dve farby 8 × 8.
type Makroblok = [u8; 384];
/// Začiatok roviny a krok riadkov v makrobloku.
const ROVINY: [(usize, usize); 3] = [(0, 16), (256, 8), (320, 8)];

/// Predikcia každého poľa zvlášť; zvislá zložka je v riadkoch poľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Polia {
    v: [Vektor; 2],
    /// z ktorého poľa predlohy
    pole: [usize; 2],
}

/// Pohyb makrobloku, ktorý potrebujú susedné makrobloky a obrazy B.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pohyb {
    /// vektor každého zo štyroch blokov jasu
    v: [Vektor; 4],
    polia: Option<Polia>,
    /// kópia predošlého obrazu bez údajov; obraz B na tom mieste nemá nič
    preskoceny: bool,
}

/// Čo si z makrobloku pamätá predpoveď koeficientov.
#[derive(Debug, Clone, Copy, Default)]
struct Sused {
    /// časť obrazu, v ktorej je; z inej sa nepredpovedá
    cast: u32,
    intra: bool,
    krok: i32,
    dc: [i32; 6],
    /// prvý riadok a prvý stĺpec koeficientov každého bloku
    ac: [[[i16; 7]; 2]; 6],
}

/// Časy pre odvodené vektory obrazu B: od predošlej predlohy po tento obraz a po nasledujúcu predlohu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Casy {
    pub sem: i32,
    pub spolu: i32,
    /// to isté v poliach
    pub sem_poli: i32,
    pub spolu_poli: i32,
}

#[derive(Debug, Clone, Copy)]
enum Predikcia {
    Jeden(Vektor),
    Styri([Vektor; 4]),
    Polia(Polia),
    Gmc,
}

/// Čo majú makrobloky jedného obrazu spoločné.
pub struct Kontext<'a> {
    pub t: &'a Tok,
    pub h: &'a HlavickaObrazu,
    /// predošlá a nasledujúca predloha
    pub predlohy: [Option<&'a Snimka>; 2],
    /// pohyb nasledujúcej predlohy (len pre obraz B)
    pub pohyb_predlohy: &'a [Pohyb],
    pub casy: Casy,
    pub gmc: Option<Gmc>,
}

struct Stav<'a, 'b> {
    k: &'a Kontext<'a>,
    b: Bity<'b>,
    sirka: usize,
    krok: i32,
    cast: u32,
    susedia: Vec<Sused>,
    /// predpovede vektorov obrazu B [smer][pole]; zvislé v riadkoch snímky
    pmv: [[Vektor; 2]; 2],
}

/// Prostredná z troch hodnôt.
fn stredny(a: i32, b: i32, c: i32) -> i32 {
    a.max(b).min(a.min(b).max(c))
}

/// Polovica, pri ktorej zvyšok ostane polbodom.
fn pol(v: i32) -> i32 {
    (v >> 1) | (v & 1)
}

impl Kontext<'_> {
    /// Dekóduje makrobloky za hlavičkou obrazu; v `hotove` označí tie, ktoré sa podarili. Vráti počet chýb.
    pub fn obraz(&self, b: Bity, d: &[u8], s: &mut Snimka, hotove: &mut [bool], pohyb: &mut [Pohyb]) -> u64 {
        let mut st = Stav {
            k: self,
            b,
            sirka: self.t.mb().0,
            krok: self.h.kvant,
            cast: 1,
            susedia: vec![Sused::default(); hotove.len()],
            pmv: [[[0; 2]; 2]; 2],
        };
        let (mut a, mut chyb) = (0, 0);
        loop {
            let dalsia = match st.makrobloky(&mut a, s, hotove, pohyb) {
                Ok(dalsia) => dalsia,
                Err(Poskodeny) => {
                    chyb += 1;
                    st.najdi_znacku(d, a)
                }
            };
            let Some((b, od, krok)) = dalsia else { return chyb };
            (st.b, st.krok, a) = (b, krok, od);
            st.cast += 1;
            st.pmv = [[[0; 2]; 2]; 2];
        }
    }

    /// Chýbajúci makroblok nahradí tým, čo na jeho mieste bolo predtým.
    pub fn nahrad(&self, s: &mut Snimka, miesto: (usize, usize)) {
        if self.predlohy[0].is_some() {
            let mut m = [0; 384];
            self.predikcia(0, &Predikcia::Jeden([0; 2]), miesto, &mut m, false);
            uloz(s, miesto, &m);
        }
    }

    fn predikcia(
        &self,
        smer: usize,
        p: &Predikcia,
        (mx, my): (usize, usize),
        von: &mut Makroblok,
        spriemeruj: bool,
    ) {
        let Some(r) = self.predlohy[smer] else { return };
        let nadol = self.h.nadol;
        // vektor jasu → polbody farby
        let na_pol = |v: Vektor| if self.t.stvrt { v.map(|x| x / 2) } else { v };
        let jas = |von: &mut Makroblok, (od, skok): (usize, usize), pole, b: Blok| {
            let p = Predloha { rovina: &r.0[0], pole };
            let kam = if self.t.stvrt { stvrtbody } else { predikuj };
            kam(p, b, &mut von[od..], 16 * skok, spriemeruj);
        };
        let farby = |von: &mut Makroblok, (riadok, skok): (usize, usize), pole, b: Blok| {
            for (rovina, (od, krok)) in r.0.iter().zip(ROVINY).skip(1) {
                predikuj(
                    Predloha { rovina, pole },
                    b,
                    &mut von[od + riadok * krok..],
                    krok * skok,
                    spriemeruj,
                );
            }
        };
        let blok = |x, y, sirka, vyska, vektor| Blok { x, y, sirka, vyska, vektor, nadol };
        match p {
            Predikcia::Jeden(v) => {
                jas(von, (0, 1), None, blok(mx * 16, my * 16, 16, 16, *v));
                farby(von, (0, 1), None, blok(mx * 8, my * 8, 8, 8, na_pol(*v).map(pol)));
            }
            Predikcia::Styri(v) => {
                for (i, v) in v.iter().enumerate() {
                    let (x, y) = (i % 2 * 8, i / 2 * 8);
                    jas(von, (y * 16 + x, 1), None, blok(mx * 16 + x, my * 16 + y, 8, 8, *v));
                }
                let farba = [0, 1].map(|os| {
                    let sucet: i32 = v.iter().map(|v| na_pol(*v)[os]).sum();
                    let zvysok = match sucet.abs() & 15 {
                        0..=2 => 0,
                        14.. => 2,
                        _ => 1,
                    };
                    sucet.signum() * ((sucet.abs() >> 4) * 2 + zvysok)
                });
                farby(von, (0, 1), None, blok(mx * 8, my * 8, 8, 8, farba));
            }
            Predikcia::Polia(p) => {
                for i in 0..2 {
                    let pole = Some(p.pole[i]);
                    jas(von, (i * 16, 2), pole, blok(mx * 16, my * 8, 16, 8, p.v[i]));
                    farby(von, (i, 2), pole, blok(mx * 8, my * 4, 8, 4, na_pol(p.v[i]).map(pol)));
                }
            }
            Predikcia::Gmc => {
                let Some(g) = &self.gmc else { return };
                for (i, (rovina, (od, krok))) in r.0.iter().zip(ROVINY).enumerate() {
                    g.predikuj(rovina, i, (mx * krok, my * krok), krok, &mut von[od..], krok);
                }
            }
        }
    }
}

/// Prenesie makroblok do obrazu.
fn uloz(s: &mut Snimka, (mx, my): (usize, usize), m: &Makroblok) {
    for ((od, krok), r) in ROVINY.into_iter().zip(&mut s.0) {
        for (i, z) in m[od..od + krok * krok].chunks_exact(krok).enumerate() {
            let c = (my * krok + i) * r.sirka + mx * krok;
            r.v[c..c + krok].copy_from_slice(z);
        }
    }
}

/// Transformuje blok a zapíše ho na miesto v makrobloku.
#[inline(always)]
fn zapis(m: &mut Makroblok, (od, krok): (usize, usize), k: &[i16; 64], f: impl Fn(u8, i16) -> i16) {
    let v = spatna_nahor(k);
    for (r, z) in m[od..].chunks_mut(krok).zip(v.as_chunks::<8>().0) {
        if let Some(c) = r.first_chunk_mut::<8>() {
            *c = std::array::from_fn(|i| f(c[i], z[i]).clamp(0, 255) as u8);
        }
    }
}

/// Miesto bloku v makrobloku: začiatok a krok riadkov.
fn miesto_bloku(i: usize, po_poliach: bool) -> (usize, usize) {
    match i {
        0..4 if po_poliach => (i % 2 * 8 + i / 2 * 16, 32),
        0..4 => (i % 2 * 8 + i / 2 * 128, 16),
        _ => (ROVINY[i - 3].0, 8),
    }
}

impl<'b> Stav<'_, 'b> {
    /// Makrobloky od `a` po koniec obrazu (`None`) alebo po deliacu značku (čo je za ňou).
    fn makrobloky(
        &mut self,
        a: &mut usize,
        s: &mut Snimka,
        hotove: &mut [bool],
        pohyb: &mut [Pohyb],
    ) -> Vysledok<Option<(Bity<'b>, usize, i32)>> {
        let mut m = [0; 384];
        while *a < hotove.len() {
            if a.is_multiple_of(self.sirka) {
                self.pmv = [[[0; 2]; 2]; 2];
            }
            self.susedia[*a] = Sused { cast: self.cast, ..Sused::default() };
            pohyb[*a] = Pohyb::default();
            if self.k.h.druh == Druh::B {
                self.makroblok_b(*a, s, &mut m)?;
            } else {
                self.makroblok(*a, s, &mut m, pohyb)?;
            }
            if self.b.za_koncom() {
                return Err(Poskodeny);
            }
            hotove[*a] = true;
            *a += 1;
            if let Some(b) = self.pred_znackou() {
                return self.za_znackou(b, *a).map(Some).ok_or(Poskodeny);
            }
        }
        Ok(None)
    }

    /// Je tu výplň po celý bajt a za ňou deliaca značka?
    fn pred_znackou(&self) -> Option<Bity<'b>> {
        if !self.k.t.znacky {
            return None;
        }
        let n = self.b.do_bajtu();
        let nul = self.k.h.nul_znacky();
        let mut b = self.b.clone();
        (b.citaj(n) == (1 << (n - 1)) - 1 && b.citaj(nul + 1) == 1).then_some(b)
    }

    fn za_znackou(&self, mut b: Bity<'b>, najmenej: usize) -> Option<(Bity<'b>, usize, i32)> {
        let (a, krok) = self.k.h.cast(&mut b, self.k.t)?;
        (a >= najmenej).then_some((b, a, krok))
    }

    /// Po chybe: ďalšia deliaca značka, za ktorou pokračujú makrobloky od `najmenej`.
    fn najdi_znacku(&self, d: &'b [u8], najmenej: usize) -> Option<(Bity<'b>, usize, i32)> {
        if !self.k.t.znacky {
            return None;
        }
        let nul = self.k.h.nul_znacky();
        let od = (self.b.poloha() / 8).saturating_sub(8).max(1);
        (od..d.len()).filter(|&i| d[i] == 0 && d.get(i + 1) == Some(&0)).find_map(|i| {
            let mut b = Bity::nove(d);
            b.posun(8 * i as u32);
            (b.citaj(nul + 1) == 1).then(|| self.za_znackou(b, najmenej + 1)).flatten()
        })
    }

    fn miesto(&self, a: usize) -> (usize, usize) {
        (a % self.sirka, a / self.sirka)
    }

    /// Makroblok o (dx, dy) vedľa, ak je v tej istej časti obrazu.
    fn vedla(&self, a: usize, dx: isize, dy: isize) -> Option<usize> {
        let (x, y) = self.miesto(a);
        let x = x.checked_add_signed(dx).filter(|x| *x < self.sirka)?;
        let i = y.checked_add_signed(dy)? * self.sirka + x;
        (self.susedia[i].cast == self.cast).then_some(i)
    }

    /// Predpoveď vektora bloku `n` z troch susedných blokov.
    fn predpoved(&self, a: usize, n: usize, pohyb: &[Pohyb]) -> Vektor {
        let daj = |dx, dy, blok: usize| self.vedla(a, dx, dy).map(|i| pohyb[i].v[blok]);
        let tu = |blok: usize| Some(pohyb[a].v[blok]);
        let okolo = match n {
            0 => [daj(-1, 0, 1), daj(0, -1, 2), daj(1, -1, 2)],
            1 => [tu(0), daj(0, -1, 3), daj(1, -1, 2)],
            2 => [daj(-1, 0, 3), tu(0), tu(1)],
            _ => [tu(2), tu(0), tu(1)],
        };
        // jediný platný sused platí sám
        if let (1, Some(v)) = (okolo.iter().flatten().count(), okolo.iter().flatten().next()) {
            return *v;
        }
        let [p, q, r] = okolo.map(Option::unwrap_or_default);
        [0, 1].map(|os| stredny(p[os], q[os], r[os]))
    }

    /// Jedna zložka vektora s predpoveďou a rozsahom `f`.
    fn zlozka(&mut self, predpoved: i32, f: u32) -> Vysledok<i32> {
        let velkost = i32::from(TABULKY.vektor.citaj(&mut self.b).ok_or(Poskodeny)?);
        if velkost == 0 {
            return Ok(predpoved);
        }
        let zaporna = self.b.bit();
        let r = f - 1;
        let zvysok = if r > 0 { self.b.citaj(r).cast_signed() } else { 0 };
        let zmena = ((velkost - 1) << r) + zvysok + 1;
        let v = predpoved + if zaporna { -zmena } else { zmena };
        // rozsah je kruhový
        let pol = 32 << r;
        Ok((v + pol).rem_euclid(2 * pol) - pol)
    }

    fn vektor(&mut self, p: Vektor, f: u32) -> Vysledok<Vektor> {
        Ok([self.zlozka(p[0], f)?, self.zlozka(p[1], f)?])
    }

    fn zmen_krok(&mut self, o: i32) {
        self.krok = (self.krok + o).clamp(1, 31);
    }

    /// Makroblok obrazu I, P alebo S.
    fn makroblok(
        &mut self,
        a: usize,
        s: &mut Snimka,
        m: &mut Makroblok,
        pohyb: &mut [Pohyb],
    ) -> Vysledok<()> {
        let (h, t) = (self.k.h, self.k.t);
        let miesto = self.miesto(a);
        let kod = loop {
            if h.druh != Druh::I && self.b.bit() {
                let p = if h.druh == Druh::S {
                    pohyb[a] = self.pohyb_obrazu(miesto);
                    Predikcia::Gmc
                } else {
                    pohyb[a].preskoceny = true;
                    Predikcia::Jeden([0; 2])
                };
                self.k.predikcia(0, &p, miesto, m, false);
                uloz(s, miesto, m);
                return Ok(());
            }
            let tabulka = if h.druh == Druh::I { &TABULKY.mcbpc_intra } else { &TABULKY.mcbpc_inter };
            let kod = tabulka.citaj(&mut self.b).ok_or(Poskodeny)?;
            if kod != VYPLN {
                break kod;
            }
            if self.b.za_koncom() {
                return Err(Poskodeny);
            }
        };
        let (druh, farby) = (kod >> 2, kod & 3);
        let intra = druh >= 3;
        let gmc = h.druh == Druh::S && druh < 2 && self.b.bit();
        let predpovedaj_ac = intra && self.b.bit();
        let jas = TABULKY.cbpy.citaj(&mut self.b).ok_or(Poskodeny)?;
        let bloky = if intra { jas } else { 15 - jas } << 2 | farby;
        let dc_zvlast = self.krok < h.prah_dc;
        if matches!(druh, 1 | 4) {
            let o = [-1, -2, 1, 2][self.b.citaj(2) as usize];
            self.zmen_krok(o);
        }
        let po_poliach = t.prekladany && (intra || bloky != 0) && self.b.bit();
        if intra {
            self.susedia[a].intra = true;
            self.susedia[a].krok = self.krok;
            for i in 0..6 {
                let k = self.blok_intra(a, i, bloky & (32 >> i) != 0, dc_zvlast, predpovedaj_ac)?;
                zapis(m, miesto_bloku(i, po_poliach), &k, |_, v| v);
            }
            uloz(s, miesto, m);
            return Ok(());
        }
        let p = if gmc {
            pohyb[a] = self.pohyb_obrazu(miesto);
            Predikcia::Gmc
        } else if druh == 2 {
            for n in 0..4 {
                let predpoved = self.predpoved(a, n, pohyb);
                pohyb[a].v[n] = self.vektor(predpoved, h.f[0])?;
            }
            Predikcia::Styri(pohyb[a].v)
        } else if t.prekladany && self.b.bit() {
            let pole = [self.b.citaj(1) as usize, self.b.citaj(1) as usize];
            let p = self.predpoved(a, 0, pohyb);
            let p = [p[0], p[1] / 2];
            let polia = Polia { v: [self.vektor(p, h.f[0])?, self.vektor(p, h.f[0])?], pole };
            // susedom sa ponúkne priemer oboch polí v riadkoch snímky
            let [x, y] = polia.v;
            pohyb[a] =
                Pohyb { v: [[pol(x[0] + y[0]), x[1] + y[1]]; 4], polia: Some(polia), preskoceny: false };
            Predikcia::Polia(polia)
        } else {
            let predpoved = self.predpoved(a, 0, pohyb);
            let v = self.vektor(predpoved, h.f[0])?;
            pohyb[a].v = [v; 4];
            Predikcia::Jeden(v)
        };
        self.k.predikcia(0, &p, miesto, m, false);
        self.rozdiely(m, bloky, po_poliach)?;
        uloz(s, miesto, m);
        Ok(())
    }

    fn pohyb_obrazu(&self, miesto: (usize, usize)) -> Pohyb {
        let v = self.k.gmc.as_ref().map_or([0; 2], |g| g.vektor(miesto, self.k.t.stvrt, self.k.h.f[0]));
        Pohyb { v: [v; 4], polia: None, preskoceny: false }
    }

    fn makroblok_b(&mut self, a: usize, s: &mut Snimka, m: &mut Makroblok) -> Vysledok<()> {
        let (h, t) = (self.k.h, self.k.t);
        let miesto = self.miesto(a);
        let predloha = self.k.pohyb_predlohy.get(a).copied().unwrap_or_default();
        if predloha.preskoceny {
            self.k.predikcia(0, &Predikcia::Jeden([0; 2]), miesto, m, false);
            uloz(s, miesto, m);
            return Ok(());
        }
        let (mut priamo, mut smery, mut bloky, mut po_poliach) = (true, [true; 2], 0, false);
        let mut zmena = [0; 2];
        let mut predikcie = [Predikcia::Jeden([0; 2]); 2];
        if !self.b.bit() {
            let ma_bloky = !self.b.bit();
            // druh: 1 priamo, 01 oba smery, 001 dozadu, 0001 dopredu
            (priamo, smery) = match self.b.pozri(4) {
                8.. => (true, [true; 2]),
                4.. => (false, [true; 2]),
                2.. => (false, [false, true]),
                1 => (false, [true, false]),
                0 => return Err(Poskodeny),
            };
            self.b.posun(if priamo {
                1
            } else if smery == [true; 2] {
                2
            } else if smery[1] {
                3
            } else {
                4
            });
            if ma_bloky {
                bloky = self.b.citaj(6) as u8;
            }
            if !priamo && bloky != 0 && self.b.bit() {
                let o = if self.b.bit() { 2 } else { -2 };
                self.zmen_krok(o);
            }
            po_poliach = t.prekladany && bloky != 0 && self.b.bit();
            if priamo {
                zmena = self.vektor([0; 2], 1)?;
            } else {
                let polia = t.prekladany && self.b.bit();
                let mut pole = [[0; 2]; 2];
                if polia {
                    for p in (0..2).filter(|s| smery[*s]) {
                        pole[p] = [self.b.citaj(1) as usize, self.b.citaj(1) as usize];
                    }
                }
                for smer in (0..2).filter(|s| smery[*s]) {
                    predikcie[smer] = if polia {
                        let mut v = [[0; 2]; 2];
                        for (i, v) in v.iter_mut().enumerate() {
                            let p = self.pmv[smer][i];
                            *v = self.vektor([p[0], p[1] / 2], h.f[smer])?;
                            self.pmv[smer][i] = [v[0], v[1] * 2];
                        }
                        Predikcia::Polia(Polia { v, pole: pole[smer] })
                    } else {
                        let v = self.vektor(self.pmv[smer][0], h.f[smer])?;
                        self.pmv[smer] = [v; 2];
                        Predikcia::Jeden(v)
                    };
                }
            }
        }
        if priamo {
            predikcie = self.odvodene(&predloha, zmena);
        }
        let mut druha = false;
        for smer in (0..2).filter(|s| smery[*s]) {
            self.k.predikcia(smer, &predikcie[smer], miesto, m, druha);
            druha = true;
        }
        self.rozdiely(m, bloky, po_poliach)?;
        uloz(s, miesto, m);
        Ok(())
    }

    /// Vektory obrazu B odvodené z pohybu nasledujúcej predlohy podľa pomeru časov (7.6.9.5 a 7.7.2.3).
    fn odvodene(&self, p: &Pohyb, zmena: Vektor) -> [Predikcia; 2] {
        let c = &self.k.casy;
        let dvojica = |v: Vektor, sem: i32, spolu: i32| -> [Vektor; 2] {
            let dopredu = [0, 1].map(|os| v[os] * sem / spolu + zmena[os]);
            let dozadu = [0, 1]
                .map(|os| if zmena[os] == 0 { v[os] * (sem - spolu) / spolu } else { dopredu[os] - v[os] });
            [dopredu, dozadu]
        };
        if let Some(polia) = p.polia {
            let mut von =
                [Polia { v: [[0; 2]; 2], pole: polia.pole }, Polia { v: [[0; 2]; 2], pole: [0, 1] }];
            for i in 0..2 {
                // o koľko polí je predloha tohto poľa bližšie alebo ďalej
                let o = i as i32 - polia.pole[i] as i32;
                let o = if self.k.h.horne_skor { o } else { -o };
                let v = dvojica(polia.v[i], c.sem_poli + o, (c.spolu_poli + o).max(1));
                (von[0].v[i], von[1].v[i]) = (v[0], v[1]);
            }
            return von.map(Predikcia::Polia);
        }
        let v = p.v.map(|v| dvojica(v, c.sem, c.spolu.max(1)));
        // štyri rovnaké vektory dajú na polbody to isté čo jeden
        if !self.k.t.stvrt && p.v[1..].iter().all(|x| *x == p.v[0]) {
            return v[0].map(Predikcia::Jeden);
        }
        [0, 1].map(|smer| Predikcia::Styri(v.map(|v| v[smer])))
    }

    /// Bloky s koeficientmi sa pripočítajú k predikcii.
    fn rozdiely(&mut self, m: &mut Makroblok, bloky: u8, po_poliach: bool) -> Vysledok<()> {
        for i in (0..6).filter(|i| bloky & (32 >> i) != 0) {
            let mut k = [0; 64];
            let poradie = if self.k.h.ine_poradie { &PRE_POLIA } else { &CIKCAK };
            self.koeficienty(&mut k, 0, &TABULKY.koeficienty[0], poradie)?;
            self.kvantovanie(&mut k, false);
            zapis(m, miesto_bloku(i, po_poliach), &k, |c, v| i16::from(c) + v);
        }
        Ok(())
    }

    /// Násobok DC podľa kroku kvantovania.
    fn mierka_dc(&self, i: usize) -> i32 {
        let q = self.krok;
        match (i < 4, q) {
            (_, ..5) => 8,
            (true, ..9) => 2 * q,
            (true, ..25) => q + 8,
            (true, _) => 2 * q - 16,
            (false, ..25) => (q + 13) / 2,
            (false, _) => q - 6,
        }
    }

    fn blok_intra(
        &mut self,
        a: usize,
        i: usize,
        ma_koeficienty: bool,
        dc_zvlast: bool,
        predpovedaj_ac: bool,
    ) -> Vysledok<[i16; 64]> {
        // susedné bloky vľavo, vľavo hore a hore: (makroblok, blok v ňom)
        let intra = |dx, dy| self.vedla(a, dx, dy).filter(|i| self.susedia[*i].intra);
        let [vlavo, sikmo, hore] = match i {
            0 => [(intra(-1, 0), 1), (intra(-1, -1), 3), (intra(0, -1), 2)],
            1 => [(Some(a), 0), (intra(0, -1), 2), (intra(0, -1), 3)],
            2 => [(intra(-1, 0), 3), (intra(-1, 0), 1), (Some(a), 0)],
            3 => [(Some(a), 2), (Some(a), 0), (Some(a), 1)],
            _ => [(intra(-1, 0), i), (intra(-1, -1), i), (intra(0, -1), i)],
        };
        let dc = |(m, b): (Option<usize>, usize)| m.map_or(1_024, |m| self.susedia[m].dc[b]);
        let (l, u, h) = (dc(vlavo), dc(sikmo), dc(hore));
        // predpovedá sa v smere, v ktorom sa DC mení menej
        let zhora = (l - u).abs() < (u - h).abs();
        let zdroj = if zhora { hore } else { vlavo };
        let mierka = self.mierka_dc(i);
        let predpoved = (if zhora { h } else { l } + mierka / 2) / mierka;

        let poradie = match (self.k.h.ine_poradie, predpovedaj_ac, zhora) {
            (true, ..) | (_, true, false) => &PRE_POLIA,
            (_, true, true) => &VODOROVNE,
            _ => &CIKCAK,
        };
        let mut k = [0; 64];
        if dc_zvlast {
            let n = TABULKY.velkost[usize::from(i >= 4)].citaj(&mut self.b).ok_or(Poskodeny)?;
            k[0] = rozdiel(&mut self.b, n.into()) as i16;
            if n > 8 {
                self.b.posun(1);
            }
        }
        if ma_koeficienty {
            self.koeficienty(&mut k, usize::from(dc_zvlast), &TABULKY.koeficienty[1], poradie)?;
        }
        if let (true, (Some(m), b)) = (predpovedaj_ac, zdroj) {
            let z = &self.susedia[m];
            for (j, v) in z.ac[b][usize::from(!zhora)].iter().enumerate() {
                let c = &mut k[if zhora { j + 1 } else { 8 * (j + 1) }];
                let v = i32::from(*v) * z.krok;
                let v = if z.krok == self.krok { v } else { v + v.signum() * (self.krok >> 1) } / self.krok;
                *c = (i32::from(*c) + v).clamp(-2_048, 2_047) as i16;
            }
        }
        let dc = ((i32::from(k[0]) + predpoved) * mierka).clamp(0, 2_047);
        let tu = &mut self.susedia[a];
        tu.dc[i] = dc;
        tu.ac[i] = [std::array::from_fn(|j| k[j + 1]), std::array::from_fn(|j| k[8 * (j + 1)])];
        k[0] = dc as i16;
        self.kvantovanie(&mut k, true);
        Ok(k)
    }

    /// Prevedie úrovne na koeficienty; DC intra bloku už je hotové.
    fn kvantovanie(&self, k: &mut [i16; 64], intra: bool) {
        let q = self.krok;
        let od = usize::from(intra);
        let Some(matice) = &self.k.t.matice else {
            let zaklad = (q - 1) | 1;
            for c in k[od..].iter_mut().filter(|c| **c != 0) {
                let v = i32::from(*c);
                *c = (2 * q * v + v.signum() * zaklad).clamp(-2_048, 2_047) as i16;
            }
            return;
        };
        let matica = &matice[usize::from(!intra)];
        for (c, vaha) in k.iter_mut().zip(matica).skip(od).filter(|(c, _)| **c != 0) {
            let v = i32::from(*c);
            let v = (2 * v + if intra { 0 } else { v.signum() }) * i32::from(*vaha) * q / 16;
            *c = v.clamp(-2_048, 2_047) as i16;
        }
        if k.iter().fold(0, |a, v| a ^ v) & 1 == 0 {
            // párny súčet: dekodéry s inou presnosťou by sa inak časom rozišli
            k[63] ^= 1;
        }
    }

    fn koeficienty(
        &mut self,
        k: &mut [i16; 64],
        od: usize,
        tab: &Koeficienty,
        poradie: &[u8; 64],
    ) -> Vysledok<()> {
        let mut i = od;
        loop {
            let z = tab.najdi(self.b.pozri(12));
            self.b.posun(z.dlzka.into());
            let (posledny, nul, velkost) = match (z.dlzka, z.velkost) {
                (0, _) => return Err(Poskodeny),
                (_, 0) => self.mimo_tabulky(tab)?,
                (_, v) => (z.posledny, z.nul, if self.b.bit() { -i32::from(v) } else { i32::from(v) }),
            };
            i += usize::from(nul);
            let miesto = *poradie.get(i).ok_or(Poskodeny)?;
            k[usize::from(miesto)] = velkost as i16;
            i += 1;
            if posledny {
                return Ok(());
            }
        }
    }

    /// Koeficient mimo tabuľky: väčšia veľkosť, viac núl alebo priamy zápis (7.4.1.3).
    fn mimo_tabulky(&mut self, tab: &Koeficienty) -> Vysledok<(bool, u8, i32)> {
        let priamo = self.b.pozri(2) == 3;
        if priamo {
            self.b.posun(2);
            let (posledny, nul) = (self.b.bit(), self.b.citaj(6) as u8);
            self.b.posun(1);
            let v = self.b.so_znamienkom(12);
            self.b.posun(1);
            return if v == 0 { Err(Poskodeny) } else { Ok((posledny, nul, v)) };
        }
        let viac_nul = self.b.bit();
        if viac_nul {
            self.b.posun(1);
        }
        let mut z = tab.najdi(self.b.pozri(12));
        self.b.posun(z.dlzka.into());
        if z.velkost == 0 {
            return Err(Poskodeny);
        }
        let p = usize::from(z.posledny);
        let mut velkost = i32::from(z.velkost);
        if viac_nul {
            z.nul += tab.najviac_nul[p][usize::from(z.velkost)] + 1;
        } else {
            velkost += i32::from(tab.najviac[p][usize::from(z.nul)]);
        }
        Ok((z.posledny, z.nul, if self.b.bit() { -velkost } else { velkost }))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn stredna_hodnota_a_polovica() {
        assert_eq!([stredny(1, 2, 3), stredny(3, 1, 2), stredny(5, 5, 0), stredny(-1, 7, 3)], [2, 2, 5, 3]);
        assert_eq!([pol(4), pol(5), pol(6), pol(7), pol(-1), pol(-4)], [2, 3, 3, 3, -1, -2]);
    }
}

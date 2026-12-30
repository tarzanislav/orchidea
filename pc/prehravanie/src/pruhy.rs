// SPDX-License-Identifier: Apache-2.0
//! **Čierne pruhy, ktoré sú súčasťou obrazu** (širokouhlý film uložený ako 16 : 9, starý film v širokom obraze): kde sú
//! a koľko obrazu možno odrezať, aby bol film väčší.
//!
//! Vlastný postup. Dva razy za sekundu dostane najjasnejší bod každého riadka a stĺpca a drží sa troch pravidiel:
//! - **Radšej neorezať než odrezať film.** Pruhy musia byť na oboch stranách a na tom istom mieste v celom rade
//!   meraní; platí najmenšia nameraná šírka. Tmavá scéna okraj neurčuje.
//! - **Keď sa v odrezanej časti niečo objaví** (scéna cez celú obrazovku, titulky v pruhu), ukáže sa hneď.
//! - **Obraz neskáče:** po každom takom návrate sa na ďalšie orezanie čaká osemkrát dlhšie.

/// Koľko bodov treba odrezať z každej strany.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Orez {
    pub vlavo: u32,
    pub hore: u32,
    pub vpravo: u32,
    pub dole: u32,
}

impl Orez {
    /// Viditeľná časť `okno` (vľavo, hore, šírka, výška) bez pruhov.
    pub fn pouzi(self, [x, y, s, v]: [u32; 4]) -> [u32; 4] {
        if self.vlavo + self.vpravo >= s || self.hore + self.dole >= v {
            return [x, y, s, v];
        }
        [x + self.vlavo, y + self.hore, s - self.vlavo - self.vpravo, v - self.hore - self.dole]
    }
}

/// Najtmavšia hodnota, ktorá už nie je pruh, nad čiernou v 255 stupňoch.
const NAD_CIERNOU: u8 = 8;
/// Bez bodu aspoň takto nad čiernou je snímka priveľmi tmavá na rozhodovanie.
const VIDNO: u8 = 40;
/// Toľko meraní za sebou musí sedieť, kým sa orezáva prvý raz (šesť sekúnd).
const MERANI: u32 = 12;
/// Najviac takto dlho sa po návratoch čaká (asi deväť minút).
const NAJVIAC_MERANI: u32 = 1_100;

/// Pruhy na dvoch protiľahlých stranách.
type Par = [u32; 2];

/// Jeden smer: hore a dole alebo vľavo a vpravo.
#[derive(Debug, Clone, Copy, Default)]
struct Smer {
    orezane: Par,
    /// najmenšie pruhy v tomto rade meraní a koľko meraní ich potvrdilo
    najmensie: Option<Par>,
    potvrdene: u32,
}

impl Smer {
    /// `false` = v odrezanej časti je obraz a treba ju vrátiť.
    fn drzi(&self, namerane: Par) -> bool {
        (0..2).all(|i| self.orezane[i] <= namerane[i].saturating_add(1))
    }

    fn meraj(&mut self, namerane: Par, rozmer: u32) {
        let n = zrovnaj(namerane, rozmer);
        let m = self.najmensie.unwrap_or(n);
        let (kratsi, dlhsi) = ((0..2).any(|i| n[i] + 2 < m[i]), (0..2).any(|i| n[i] > m[i] + 2));
        self.potvrdene = match (kratsi, dlhsi) {
            (true, _) => 1,
            (_, true) => self.potvrdene,
            _ => self.potvrdene + 1,
        };
        self.najmensie = Some([n[0].min(m[0]), n[1].min(m[1])]);
    }

    /// Koniec radu meraní.
    fn rozhodni(&mut self, meranych: u32) {
        let m = self.najmensie.take().unwrap_or_default();
        if std::mem::take(&mut self.potvrdene) * 2 >= meranych {
            // párne rozmery: farba má polovičné rozlíšenie
            self.orezane = m.map(|x| x.next_multiple_of(2));
        }
    }
}

/// Skutočné pruhy sú na oboch stranách rovnaké alebo takmer; tmavá stena na jednej strane nie je pruh.
fn zrovnaj([a, b]: Par, rozmer: u32) -> Par {
    let par = if a.abs_diff(b) <= rozmer / 100 + 2 { [a, b] } else { [a.min(b); 2] };
    // tenší pruh než dve stotiny nestojí za zmenu
    if (par[0] + par[1]) * 50 < rozmer { [0; 2] } else { par }
}

/// Hľadač pruhov jedného diela.
#[derive(Debug, Default)]
pub struct Pruhy {
    rozmer: (u32, u32),
    zvislo: Smer,
    vodorovne: Smer,
    meranych: u32,
    navratov: u32,
}

impl Pruhy {
    pub fn orez(&self) -> Orez {
        let ([hore, dole], [vlavo, vpravo]) = (self.zvislo.orezane, self.vodorovne.orezane);
        Orez { vlavo, hore, vpravo, dole }
    }

    /// Najjasnejší bod každého stĺpca a riadka celého obrazu (aj odrezanej časti). `cierna` = hodnota čiernej farby.
    pub fn meraj(&mut self, stlpce: &[u8], riadky: &[u8], cierna: u8) {
        let rozmer = (stlpce.len() as u32, riadky.len() as u32);
        if self.rozmer != rozmer {
            *self = Self { rozmer, ..Self::default() };
        }
        let tmavych = |v: &mut dyn Iterator<Item = &u8>| {
            v.take_while(|x| **x <= cierna.saturating_add(NAD_CIERNOU)).count() as u32
        };
        let par = |v: &[u8]| [tmavych(&mut v.iter()), tmavych(&mut v.iter().rev())];
        let (z, vod) = (par(riadky), par(stlpce));
        if !self.zvislo.drzi(z) || !self.vodorovne.drzi(vod) {
            // naraz oba smery: ďalšie meranie rozhodne odznova
            *self = Self { rozmer, navratov: self.navratov + 1, ..Self::default() };
            return;
        }
        // pruh cez tretinu obrazu je už skôr tmavá scéna
        let dost = |p: Par, r: u32| p.iter().all(|x| x * 3 < r);
        let svetla = riadky.iter().any(|x| *x >= cierna.saturating_add(VIDNO));
        if !svetla || !dost(z, rozmer.1) || !dost(vod, rozmer.0) {
            return;
        }
        self.zvislo.meraj(z, rozmer.1);
        self.vodorovne.meraj(vod, rozmer.0);
        self.meranych += 1;
        if self.meranych >= MERANI.saturating_mul(8u32.saturating_pow(self.navratov)).min(NAJVIAC_MERANI) {
            self.zvislo.rozhodni(self.meranych);
            self.vodorovne.rozhodni(self.meranych);
            self.meranych = 0;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Obraz 1920 × 1080 s pruhmi zadanej šírky (vľavo, hore, vpravo, dole).
    fn obraz([l, h, p, d]: [usize; 4], jas: u8) -> [Vec<u8>; 2] {
        let rad = |n: usize, od: usize, po: usize| {
            (0..n).map(|i| if i < od || i >= n - po { 16 + (i % 3) as u8 } else { jas }).collect()
        };
        [rad(1920, l, p), rad(1080, h, d)]
    }

    fn daj(p: &mut Pruhy, n: u32, pruhy: [usize; 4], jas: u8) -> [u32; 4] {
        let [s, r] = obraz(pruhy, jas);
        for _ in 0..n {
            p.meraj(&s, &r, 16);
        }
        let o = p.orez();
        [o.vlavo, o.hore, o.vpravo, o.dole]
    }

    #[test]
    fn sirokouhly_film() {
        let mut p = Pruhy::default();
        assert_eq!(daj(&mut p, MERANI - 1, [0, 140, 0, 140], 180), [0; 4], "ešte nie je isté");
        assert_eq!(daj(&mut p, 1, [0, 140, 0, 140], 180), [0, 140, 0, 140]);
        assert_eq!(p.orez().pouzi([0, 0, 1920, 1080]), [0, 140, 1920, 800]);
        assert_eq!(
            p.orez().pouzi([8, 4, 1920, 1080]),
            [8, 144, 1920, 800],
            "obraz dekodéra má vlastný okraj"
        );
        // nepárny a trocha posunutý pruh
        let mut p = Pruhy::default();
        assert_eq!(daj(&mut p, MERANI, [0, 131, 0, 134], 180), [0, 132, 0, 134]);
        // starý film v širokom obraze
        let mut p = Pruhy::default();
        assert_eq!(daj(&mut p, MERANI, [240, 0, 240, 0], 180), [240, 0, 240, 0]);
        // film s okrajom dookola
        let mut p = Pruhy::default();
        assert_eq!(daj(&mut p, MERANI, [240, 60, 240, 60], 180), [240, 60, 240, 60]);
    }

    #[test]
    fn co_pruh_nie_je() {
        for (pruhy, jas, preco) in [
            ([0, 0, 0, 0], 180, "film cez celý obraz"),
            ([0, 8, 0, 8], 180, "tenký okraj"),
            ([0, 140, 0, 0], 180, "len jedna strana"),
            ([0, 140, 0, 140], 45, "tmavá scéna"),
            ([0, 400, 0, 400], 180, "svetlo uprostred tmy"),
            ([700, 0, 700, 0], 180, "lampa v noci"),
        ] {
            assert_eq!(daj(&mut Pruhy::default(), 40, pruhy, jas), [0; 4], "{preco}");
        }
        // tmavá scéna, ktorej okraj sa stále hýbe
        let mut p = Pruhy::default();
        for i in 0..60 {
            daj(&mut p, 1, [0, 100 + i * 7 % 90, 0, 110 + i * 7 % 90], 180);
        }
        assert_eq!(p.orez(), Orez::default());
        // text v dolnom pruhu
        let mut p = Pruhy::default();
        assert_eq!(daj(&mut p, 40, [0, 140, 0, 60], 180), [0, 60, 0, 60]);
        assert_eq!(Orez { hore: 60, dole: 60, ..Orez::default() }.pouzi([0, 0, 100, 100]), [0, 0, 100, 100]);
    }

    /// Tmavšie scény skutočný pruh nezväčšia: platí najmenší.
    #[test]
    fn tma_pri_okraji() {
        let mut p = Pruhy::default();
        for i in 0..MERANI {
            daj(&mut p, 1, if i % 3 == 0 { [0, 200, 0, 210] } else { [0, 138, 0, 138] }, 180);
        }
        assert_eq!(p.orez(), Orez { hore: 138, dole: 138, ..Orez::default() });
    }

    #[test]
    fn navrat_a_pokoj() {
        let film = [0, 140, 0, 140];
        let mut p = Pruhy::default();
        daj(&mut p, MERANI, film, 180);
        assert_eq!(daj(&mut p, 5, [0; 4], 30), [0; 4], "aj tmavá scéna cez celú obrazovku sa ukáže hneď");
        assert_eq!(daj(&mut p, MERANI * 8 - 1, film, 180), [0; 4], "druhý raz sa čaká dlhšie");
        assert_eq!(daj(&mut p, 1, film, 180), [0, 140, 0, 140]);
        // tma ani zatmievanie orezanie nemení
        assert_eq!(daj(&mut p, 50, [0, 540, 0, 540], 16), [0, 140, 0, 140]);
        // titulok v pruhu
        assert_eq!(daj(&mut p, 1, [0, 140, 0, 40], 180), [0; 4]);
        assert_eq!(daj(&mut p, 500, film, 180), [0; 4]);
        // iná stanica
        let (s, r) = (vec![180; 720], vec![180; 576]);
        p.meraj(&s, &r, 16);
        assert_eq!((p.navratov, p.meranych), (0, 1));
        p.meraj(&[], &[], 16);
        assert_eq!(p.orez(), Orez::default());
    }
}

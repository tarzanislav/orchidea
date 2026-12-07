//! Priestorový pohyb zamerania diaľkovým ovládačom: šípka vyberie najbližší prvok v danom smere.
//!
//! Kandidát musí ležať v smere šípky (jeho stred je za hranou zameraného prvku). Skóre je vzdialenosť v smere
//! pohybu plus dvojnásobok odchýlky naprieč (prvky v tom istom rade alebo stĺpci majú prednosť); prvok, ktorý sa so
//! zameraným prekrýva naprieč, má odchýlku 0. Pri rovnosti vyhráva prvok bližšie k ľavému hornému rohu (stabilné poradie).

/// Obdĺžnik v bodoch obrazovky (1920 × 1080).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Obdlznik {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Obdlznik {
    pub const fn novy(x: f32, y: f32, w: f32, h: f32) -> Obdlznik {
        Obdlznik { x, y, w, h }
    }
    fn stred(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    /// Najmenší obdĺžnik, ktorý obsahuje oba.
    /// H57: majú dva obdĺžniky spoločnú plochu?
    pub fn prekryva(&self, o: &Obdlznik) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    pub fn spoj(&self, o: &Obdlznik) -> Obdlznik {
        let (x0, y0) = (self.x.min(o.x), self.y.min(o.y));
        let (x1, y1) = ((self.x + self.w).max(o.x + o.w), (self.y + self.h).max(o.y + o.h));
        Obdlznik::novy(x0, y0, x1 - x0, y1 - y0)
    }
}

/// Smer šípky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Smer {
    Hore,
    Dole,
    Vlavo,
    Vpravo,
}

/// Index prvku, na ktorý prejde zameranie z `aktualny` v smere `smer`; `None`, ak v tom smere nič nie je.
pub fn dalsi(prvky: &[Obdlznik], aktualny: usize, smer: Smer) -> Option<usize> {
    let a = prvky.get(aktualny)?;
    let (ax, ay) = a.stred();
    let mut najlepsi: Option<(f32, usize)> = None;
    for (i, p) in prvky.iter().enumerate() {
        if i == aktualny {
            continue;
        }
        let (px, py) = p.stred();
        // vzdialenosť v smere pohybu (od hrany zameraného) a odchýlka naprieč (0 pri prekrytí)
        let (v_smere, naprieč) = match smer {
            Smer::Vpravo => (px - (a.x + a.w), presah(a.y, a.h, p.y, p.h, ay, py)),
            Smer::Vlavo => (a.x - px, presah(a.y, a.h, p.y, p.h, ay, py)),
            Smer::Dole => (py - (a.y + a.h), presah(a.x, a.w, p.x, p.w, ax, px)),
            Smer::Hore => (a.y - py, presah(a.x, a.w, p.x, p.w, ax, px)),
        };
        if v_smere <= 0.0 {
            continue;
        }
        let skore = v_smere + 2.0 * naprieč;
        let lepsi = match najlepsi {
            None => true,
            Some((s, j)) => {
                skore < s - 1e-3 || ((skore - s).abs() <= 1e-3 && poradie(p) < poradie(&prvky[j]))
            }
        };
        if lepsi {
            najlepsi = Some((skore, i));
        }
    }
    najlepsi.map(|(_, i)| i)
}

/// Odchýlka naprieč: 0, ak sa intervaly prekrývajú, inak vzdialenosť stredov.
fn presah(a0: f32, aw: f32, b0: f32, bw: f32, ac: f32, bc: f32) -> f32 {
    if a0 < b0 + bw && b0 < a0 + aw { 0.0 } else { (ac - bc).abs() }
}

fn poradie(o: &Obdlznik) -> (i64, i64) {
    (o.y.round() as i64, o.x.round() as i64)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn mriezka_2x2() {
        let p = [
            Obdlznik::novy(0.0, 0.0, 10.0, 10.0),
            Obdlznik::novy(20.0, 0.0, 10.0, 10.0),
            Obdlznik::novy(0.0, 20.0, 10.0, 10.0),
            Obdlznik::novy(20.0, 20.0, 10.0, 10.0),
        ];
        assert_eq!(dalsi(&p, 0, Smer::Vpravo), Some(1));
        assert_eq!(dalsi(&p, 0, Smer::Dole), Some(2));
        assert_eq!(dalsi(&p, 3, Smer::Hore), Some(1));
        assert_eq!(dalsi(&p, 3, Smer::Vlavo), Some(2));
        assert_eq!(dalsi(&p, 0, Smer::Vlavo), None);
        assert_eq!(dalsi(&p, 0, Smer::Hore), None);
    }

    #[test]
    fn prekryvajuci_rad_ma_prednost_pred_blizsim_sikmym() {
        // vpravo: prvok v tom istom rade (ďalej) vyhrá nad šikmým bližším
        let p = [
            Obdlznik::novy(0.0, 0.0, 10.0, 10.0),
            Obdlznik::novy(60.0, 0.0, 10.0, 10.0),
            Obdlznik::novy(15.0, 40.0, 10.0, 10.0),
        ];
        assert_eq!(dalsi(&p, 0, Smer::Vpravo), Some(1));
    }
}

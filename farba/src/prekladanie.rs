//! Odstránenie prekladania (deinterlacing) pri zobrazení – **krok 1: bob** (zdvojenie riadkov poľa).
//!
//! Prekladaný obraz (televízne vysielanie 1080i, 576i) nesie v jednej snímke **dve polia** nasnímané v rôznom čase:
//! horné pole tvoria párne riadky (0, 2, 4 …), dolné nepárne (1, 3, 5 …). Pri zobrazení na progresívnej obrazovke
//! sa z každého poľa urobí celá snímka – z 50 polí za sekundu (50i) je 50 snímok za sekundu (50p), pohyb ostane
//! plynulý a bez „hrebeňa“ (zubov na hranách pohybujúcich sa predmetov, ktoré vzniknú pri zložení polí z dvoch
//! časov do jednej snímky).
//!
//! **Bob:** riadky poľa sa skopírujú na svoje miesto, chýbajúce riadky (patria druhému poľu) sú priemerom
//! susedného riadku poľa nad a pod nimi (lineárna interpolácia v zvislom smere); na okraji sa opakuje krajný riadok
//! poľa. Každé pole tak ostane na svojej skutočnej výške – obraz medzi poľami neposkakuje. Je to najlacnejší
//! spôsob (chladný systém: jeden priechod, len sčítanie a posun); v nehybných miestach stráca polovicu zvislého
//! rozlíšenia – to rieši až krok 2 (prispôsobenie pohybu podľa verejných publikácií).
//!
//! Pri 4:2:0 v prekladanom obraze patria polia aj riadky farby (riadok farby 0 hornému poľu, 1 dolnému …) –
//! každá rovina sa spracuje rovnako. Poloha vzoriek farby v poli (štvrť a tri štvrte riadka jasu) sa v kroku 1
//! nedopočítava [H: rozdiel je pod rozlíšením farby 4:2:0].
//!
//! Poradie polí v čase dáva dekodér (`Obraz::polia` v H.264: `Some(true)` = horné pole skôr).
//! Na krabičke patrí do shadera GPU (prehrávač); toto je referenčná implementácia a skúšky.

use orchidea_jadro::paralel;

/// Pole prekladaného obrazu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pole {
    /// párne riadky (0, 2, 4 …)
    Horne,
    /// nepárne riadky (1, 3, 5 …)
    Dolne,
}

impl Pole {
    fn parita(self) -> usize {
        match self {
            Pole::Horne => 0,
            Pole::Dolne => 1,
        }
    }
}

/// Polia v poradí zobrazenia: `horne_skor` = horné pole bolo nasnímané (a zobrazí sa) skôr.
pub fn poradie(horne_skor: bool) -> [Pole; 2] {
    if horne_skor { [Pole::Horne, Pole::Dolne] } else { [Pole::Dolne, Pole::Horne] }
}

/// Vzorka roviny (8 alebo až 16 bitov).
pub trait Vzorka: Copy + Send + Sync {
    /// Priemer dvoch vzoriek zaokrúhlený nahor pri polovici – `(a + b + 1) / 2`.
    fn priemer(a: Self, b: Self) -> Self;
}

impl Vzorka for u8 {
    fn priemer(a: u8, b: u8) -> u8 {
        ((a as u16 + b as u16 + 1) >> 1) as u8
    }
}

impl Vzorka for u16 {
    fn priemer(a: u16, b: u16) -> u16 {
        ((a as u32 + b as u32 + 1) >> 1) as u16
    }
}

/// Rovina vzoriek prekladaného obrazu: `vyska` riadkov po `krok` vzoriek, z nich `sirka` platných.
#[derive(Debug, Clone, Copy)]
pub struct Rovina<'a, T> {
    pub vzorky: &'a [T],
    pub sirka: usize,
    pub vyska: usize,
    pub krok: usize,
}

/// Bob jednej roviny: progresívna rovina `sirka × vyska` (bez medzier medzi riadkami) z poľa `pole`. Riadky poľa
/// sa skopírujú, ostatné sú priemerom susedných riadkov poľa (na okraji krajný riadok poľa). Pri výške 1 je
/// výsledok kópia.
///
/// Panika, ak `vstup` nemá `vyska` riadkov po `krok ≥ sirka` vzoriek.
pub fn bob<T: Vzorka>(vstup: &Rovina<T>, pole: Pole) -> Vec<T> {
    let (w, h, krok) = (vstup.sirka, vstup.vyska, vstup.krok);
    assert!(krok >= w && vstup.vzorky.len() >= h.saturating_sub(1) * krok + w, "rovina menšia ako rozmer");
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let p = pole.parita();
    let riadok = |y: usize| &vstup.vzorky[y * krok..y * krok + w];
    if p >= h {
        // výška 1 a dolné pole: pole nemá riadok – kópia obrazu
        return riadok(0).to_vec();
    }
    // riadky poľa: p, p + 2, … , posledny
    let (prvy, posledny) = (p, p + (h - 1 - p) / 2 * 2);
    let mut von = vec![riadok(0)[0]; w * h];
    paralel::pre_kusy(&mut von, w, |y, o| {
        if y % 2 == p % 2 && y < h {
            o.copy_from_slice(riadok(y));
        } else if y < prvy {
            o.copy_from_slice(riadok(prvy));
        } else if y > posledny {
            o.copy_from_slice(riadok(posledny));
        } else {
            let (a, b) = (riadok(y - 1), riadok(y + 1));
            for ((v, &x), &z) in o.iter_mut().zip(a).zip(b) {
                *v = T::priemer(x, z);
            }
        }
    });
    von
}

/// Bob celej snímky (napr. Y′, Cb, Cr): dve progresívne snímky v poradí zobrazenia (`horne_skor`), každá
/// s rovnakým počtom rovín ako vstup.
pub fn bob_snimky<T: Vzorka>(roviny: &[Rovina<T>], horne_skor: bool) -> [Vec<Vec<T>>; 2] {
    poradie(horne_skor).map(|pole| roviny.iter().map(|r| bob(r, pole)).collect())
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn rovina(v: &[u8], w: usize, h: usize) -> Rovina<'_, u8> {
        Rovina { vzorky: v, sirka: w, vyska: h, krok: w }
    }

    #[test]
    fn riadky_pola_kopia_ostatne_priemer() {
        // 3 × 6, každý riadok iná hodnota
        let v: Vec<u8> = (0..6u8).flat_map(|y| [y * 40, y * 40 + 1, y * 40 + 3]).collect();
        let r = rovina(&v, 3, 6);
        let horne = bob(&r, Pole::Horne);
        let dolne = bob(&r, Pole::Dolne);
        for y in 0..6 {
            let riadok = |x: &Vec<u8>| x[y * 3..y * 3 + 3].to_vec();
            let vstup = v[y * 3..y * 3 + 3].to_vec();
            if y % 2 == 0 {
                assert_eq!(riadok(&horne), vstup, "horné pole: riadok {y} skopírovaný");
            } else {
                assert_eq!(riadok(&dolne), vstup, "dolné pole: riadok {y} skopírovaný");
            }
        }
        // horné pole: riadok 1 = priemer 0 a 2, posledný (5) = riadok 4
        assert_eq!(&horne[3..6], &[40, 41, 43]);
        assert_eq!(&horne[15..18], &v[12..15]);
        // dolné pole: riadok 0 = riadok 1, riadok 2 = priemer 1 a 3
        assert_eq!(&dolne[0..3], &v[3..6]);
        assert_eq!(&dolne[6..9], &[80, 81, 83]);
        // zaokrúhlenie (1 + 2 + 1) / 2 = 2
        assert_eq!(u8::priemer(1, 2), 2);
        assert_eq!(u16::priemer(1023, 1022), 1023);
    }

    #[test]
    fn poradie_poli_a_cela_snimka() {
        assert_eq!(poradie(true), [Pole::Horne, Pole::Dolne]);
        assert_eq!(poradie(false), [Pole::Dolne, Pole::Horne]);
        // 4:2:0 – jas 4 × 4, farba 2 × 2 s krokom 3 (medzera na konci riadka)
        let y: Vec<u8> = (0..16).collect();
        let c: Vec<u8> = vec![10, 20, 99, 30, 40, 99];
        let roviny = [
            Rovina { vzorky: &y[..], sirka: 4, vyska: 4, krok: 4 },
            Rovina { vzorky: &c[..], sirka: 2, vyska: 2, krok: 3 },
            Rovina { vzorky: &c[..], sirka: 2, vyska: 2, krok: 3 },
        ];
        let [prva, druha] = bob_snimky(&roviny, false);
        assert_eq!(prva[0], bob(&roviny[0], Pole::Dolne), "dolné pole skôr");
        assert_eq!(druha[0], bob(&roviny[0], Pole::Horne));
        assert_eq!(prva[1], vec![30, 40, 30, 40], "farba z dolného poľa, bez medzery kroku");
        assert_eq!(druha[1], vec![10, 20, 10, 20]);
    }

    #[test]
    fn okraje_a_mala_vyska() {
        for h in 1..6 {
            let v: Vec<u8> = (0..h as u8).map(|y| y * 10).collect();
            let r = rovina(&v, 1, h);
            for pole in [Pole::Horne, Pole::Dolne] {
                let o = bob(&r, pole);
                assert_eq!(o.len(), h);
                for (y, &x) in o.iter().enumerate() {
                    if y % 2 == pole.parita() {
                        assert_eq!(x, v[y], "výška {h} {pole:?} riadok {y}");
                    }
                    // výsledok je vždy medzi najbližšími riadkami poľa (žiadne prestrelenie)
                    assert!(x <= v[h - 1], "výška {h} {pole:?} riadok {y}");
                }
            }
        }
    }

    /// Pohybujúci sa zvislý pruh: polia z dvoch časov (posun o 8 bodov). Zložená snímka (weave) má na hrane pruhu
    /// hrebeň, bob žiadny – každá výstupná snímka má hranu pruhu v jednom stĺpci vo všetkých riadkoch.
    #[test]
    fn pohyb_bez_hrebena() {
        let (w, h) = (64usize, 32usize);
        let snimka = |x0: usize| -> Vec<u8> {
            (0..h)
                .flat_map(|_| (0..w).map(move |x| if (x0..x0 + 16).contains(&x) { 235 } else { 16 }))
                .collect()
        };
        let (a, b) = (snimka(10), snimka(18));
        // horné pole z času A, dolné z času B
        let weave: Vec<u8> =
            (0..h).flat_map(|y| if y % 2 == 0 { &a } else { &b }[y * w..(y + 1) * w].to_vec()).collect();
        let hreben = |x: &[u8]| -> u32 {
            (1..h - 1)
                .flat_map(|y| (0..w).map(move |c| (y, c)))
                .map(|(y, c)| {
                    let (u, s, d) =
                        (x[(y - 1) * w + c] as i32, x[y * w + c] as i32, x[(y + 1) * w + c] as i32);
                    (2 * s - u - d).unsigned_abs()
                })
                .sum()
        };
        let r = rovina(&weave, w, h);
        let [prva, druha] = bob_snimky(&[r], true);
        assert!(hreben(&weave) > 10_000, "zložená snímka má hrebeň: {}", hreben(&weave));
        assert_eq!(hreben(&prva[0]), 0, "bob horného poľa bez hrebeňa");
        assert_eq!(hreben(&druha[0]), 0, "bob dolného poľa bez hrebeňa");
        assert_eq!(prva[0], a, "horné pole (čas A) = snímka A");
        assert_eq!(druha[0], b, "dolné pole (čas B) = snímka B");
    }

    /// Nehybný obraz: bob vráti obraz s chybou len v riadkoch druhého poľa (zvislý priebeh – priemer je presný).
    #[test]
    fn nehybny_zvisly_priebeh_presne_a_16_bitov() {
        let (w, h) = (8usize, 20usize);
        let v: Vec<u16> = (0..h).flat_map(|y| (0..w).map(move |_| (y * 50) as u16)).collect();
        let r = Rovina { vzorky: &v[..], sirka: w, vyska: h, krok: w };
        for pole in [Pole::Horne, Pole::Dolne] {
            let o = bob(&r, pole);
            for y in 1..h - 1 {
                assert_eq!(o[y * w], v[y * w], "{pole:?} riadok {y} (lineárny priebeh)");
            }
        }
    }

    /// Čas bobu snímky 1080i 4:2:0 (obe polia) – `cargo test --release -p orchidea-farba cas_bob -- --ignored
    /// --nocapture`.
    #[test]
    #[ignore]
    fn cas_bob_1080i() {
        let y: Vec<u8> = (0..1920 * 1080).map(|i| (i * 7 % 251) as u8).collect();
        let c: Vec<u8> = (0..960 * 540).map(|i| (i * 3 % 241) as u8).collect();
        let roviny = [
            Rovina { vzorky: &y[..], sirka: 1920, vyska: 1080, krok: 1920 },
            Rovina { vzorky: &c[..], sirka: 960, vyska: 540, krok: 960 },
            Rovina { vzorky: &c[..], sirka: 960, vyska: 540, krok: 960 },
        ];
        let mut t: Vec<f64> = (0..9)
            .map(|_| {
                let z = std::time::Instant::now();
                std::hint::black_box(bob_snimky(&roviny, true));
                z.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        t.sort_by(f64::total_cmp);
        println!("bob 1080i (2 snímky): {:.2} ms", t[4]);
    }
}
